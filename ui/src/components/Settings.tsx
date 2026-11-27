// Settings: editor options, plugins (switch on and off, then configure), and the configuration
// files. Every change is written to .ox/config.toml at once (keeping its comments), so the
// file stays the source of truth and can still be edited by hand.

import { createMemo, createSignal, For, type JSX, Match, onMount, Show, Switch } from "solid-js";
import { api, call } from "../api";
import { openPath, runCommand, saveSettings } from "../actions";
import type { McpStatus, TagRegistryInfo } from "../types";
import { allPlugins, getPlugin, pluginEnabled, pluginSettings, type SettingSpec } from "../plugins";
import { closeModal, config, openModal } from "../state";

export function Toggle(props: { on: boolean; label: string; onChange: (on: boolean) => void }) {
  return (
    <button type="button" role="switch" class="switch" aria-checked={props.on} aria-label={props.label} onClick={() => props.onChange(!props.on)}>
      <span class="switch-knob" />
    </button>
  );
}

function Row(props: { name: string; desc?: string; children: JSX.Element; onReset?: () => void }) {
  return (
    <div class="setting-row">
      <div class="setting-info">
        <div class="setting-name">{props.name}</div>
        <Show when={props.desc}>
          <div class="setting-desc">{props.desc}</div>
        </Show>
      </div>
      <div class="setting-control">
        <Show when={props.onReset}>
          <button type="button" class="btn small setting-reset" title="Back to the default" onClick={() => props.onReset!()}>
            ↺
          </button>
        </Show>
        {props.children}
      </div>
    </div>
  );
}

/** One setting's control. Text and numbers are saved when the field is left or Enter is pressed. */
export function SettingControl(props: { spec: SettingSpec; value: any; onChange: (v: any) => void }) {
  const s = props.spec;
  const commitNumber = (el: HTMLInputElement) => {
    let n = Number(el.value);
    if (!Number.isFinite(n) || el.value.trim() === "") {
      el.value = String(props.value);
      return;
    }
    if (s.type === "number") {
      if (s.min != null) n = Math.max(s.min, n);
      if (s.max != null) n = Math.min(s.max, n);
    }
    n = Math.round(n);
    el.value = String(n);
    if (n !== props.value) props.onChange(n);
  };
  return (
    <Switch>
      <Match when={s.type === "toggle"}>
        <Toggle on={!!props.value} label={s.name} onChange={props.onChange} />
      </Match>
      <Match when={s.type === "number"}>
        <span class="setting-number">
          <input
            type="number"
            value={props.value}
            min={s.type === "number" ? s.min : undefined}
            max={s.type === "number" ? s.max : undefined}
            aria-label={s.name}
            onChange={(e) => commitNumber(e.currentTarget)}
            onKeyDown={(e) => e.key === "Enter" && commitNumber(e.currentTarget)}
          />
          <Show when={s.type === "number" && s.unit}>
            <span class="setting-unit">{s.type === "number" ? s.unit : ""}</span>
          </Show>
        </span>
      </Match>
      <Match when={s.type === "select"}>
        <select value={props.value} aria-label={s.name} onChange={(e) => props.onChange(e.currentTarget.value)}>
          <For each={s.type === "select" ? s.options : []}>{(o) => <option value={o.value}>{o.label}</option>}</For>
        </select>
      </Match>
      <Match when={s.type === "text" && s.multiline}>
        <textarea
          class="setting-textarea"
          value={props.value}
          rows={4}
          spellcheck={false}
          aria-label={s.name}
          placeholder={s.type === "text" ? s.placeholder : undefined}
          onChange={(e) => e.currentTarget.value !== props.value && props.onChange(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && (e.ctrlKey || e.metaKey) && e.currentTarget.blur()}
        />
      </Match>
      <Match when={s.type === "text"}>
        <input
          value={props.value}
          spellcheck={false}
          aria-label={s.name}
          placeholder={s.type === "text" ? s.placeholder : undefined}
          onChange={(e) => e.currentTarget.value !== props.value && props.onChange(e.currentTarget.value)}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      </Match>
    </Switch>
  );
}

const EDITOR_SETTINGS: SettingSpec[] = [
  { key: "vim", type: "toggle", name: "Vim key bindings", default: true },
  { key: "line_numbers", type: "toggle", name: "Line numbers", default: false },
  { key: "line_wrap", type: "toggle", name: "Wrap long lines", default: true },
  { key: "readable_line_length", type: "number", name: "Readable line length", desc: "Maximum text width in characters; 0 uses the full pane.", default: 0, min: 0, max: 400, unit: "ch" },
  { key: "tab_size", type: "number", name: "Tab size", default: 4, min: 1, max: 16 },
  { key: "autosave_ms", type: "number", name: "Autosave delay", desc: "Time after the last edit before saving; 0 turns autosave off.", default: 1000, min: 0, max: 60000, unit: "ms" },
];

async function save(values: Record<string, unknown>) {
  await saveSettings(values);
}

function EditorSection() {
  const ed = () => (config()?.editor ?? {}) as Record<string, unknown>;
  return (
    <>
      <h2>Editor</h2>
      <For each={EDITOR_SETTINGS}>
        {(s) => (
          <Row name={s.name} desc={s.desc}>
            <SettingControl spec={s} value={ed()[s.key]} onChange={(v) => void save({ [`editor.${s.key}`]: v })} />
          </Row>
        )}
      </For>
    </>
  );
}

function PluginsSection(props: { open: (id: string) => void }) {
  return (
    <>
      <h2>Plugins</h2>
      <p class="settings-note">Optional features. Their switches and settings are stored in .ox/config.toml under [plugins.&lt;name&gt;].</p>
      <For each={allPlugins()}>
        {(p) => (
          <div class="setting-row plugin-row" data-plugin={p.id}>
            <div class="setting-info">
              <div class="setting-name">{p.name}</div>
              <div class="setting-desc">{p.description}</div>
            </div>
            <div class="setting-control">
              <Show when={p.settings.length && pluginEnabled(p.id)}>
                <button type="button" class="btn small plugin-options" title={`${p.name} options`} onClick={() => props.open(p.id)}>
                  Options
                </button>
              </Show>
              <Toggle on={pluginEnabled(p.id)} label={`Turn ${p.name} on or off`} onChange={(on) => void save({ [`plugins.${p.id}.enabled`]: on })} />
            </div>
          </div>
        )}
      </For>
    </>
  );
}

function PluginOptions(props: { id: string }) {
  const p = () => getPlugin(props.id);
  const values = createMemo(() => {
    config();
    return pluginSettings(props.id);
  });
  return (
    <Show when={p()}>
      {(plugin) => (
        <>
          <h2>{plugin().name}</h2>
          <p class="settings-note">{plugin().description}</p>
          <For each={plugin().settings}>
            {(s) => (
              <Row
                name={s.name}
                desc={s.desc}
                onReset={values()[s.key] !== s.default ? () => void save({ [`plugins.${props.id}.${s.key}`]: null }) : undefined}
              >
                <SettingControl spec={s} value={values()[s.key]} onChange={(v) => void save({ [`plugins.${props.id}.${s.key}`]: v })} />
              </Row>
            )}
          </For>
        </>
      )}
    </Show>
  );
}

function FilesSection() {
  const go = (id: string) => {
    closeModal(false);
    void runCommand(id);
  };
  const rows: [string, string, string][] = [
    ["config:open-config", "Configuration", "Every setting, including plugins, as TOML."],
    ["config:open-keymap", "Hotkeys", "Bindings for any command by its ID."],
    ["config:open-vimrc", "Vimrc", "Mappings and exmap commands."],
    ["keymap:import-obsidian", "Import Obsidian hotkeys", "From .obsidian/hotkeys.json."],
    ["config:reload", "Reload", "Re-read the configuration, keymap and vimrc."],
  ];
  return (
    <>
      <h2>Files and hotkeys</h2>
      <For each={rows}>
        {([id, name, desc]) => (
          <Row name={name} desc={desc}>
            <button type="button" class="btn small" onClick={() => go(id)}>
              {id === "config:reload" ? "Reload" : id === "keymap:import-obsidian" ? "Import" : "Open"}
            </button>
          </Row>
        )}
      </For>
    </>
  );
}

function AgentsSection() {
  const [st, setSt] = createSignal<McpStatus | null>(null);
  const [busy, setBusy] = createSignal(false);
  const [out, setOut] = createSignal<{ ok: boolean; text: string } | null>(null);
  onMount(() => void api.mcpStatus().then(setSt).catch((e) => setOut({ ok: false, text: String(e?.message ?? e) })));
  const install = async () => {
    setBusy(true);
    setOut(null);
    try {
      const r = await api.mcpInstall("local", "ox");
      setOut({ ok: true, text: r.output || "Added." });
    } catch (e) {
      setOut({ ok: false, text: (e as Error).message });
    }
    setBusy(false);
  };
  const go = (id: string) => {
    closeModal(false);
    void runCommand(id);
  };
  return (
    <>
      <h2>Claude Code</h2>
      <p class="settings-note">
        Ox's MCP server lets Claude Code search and read your notes, see the note and selection you have open (with unsaved edits), open notes for you and write
        notes, which appear here at once.
      </p>
      <Row name="MCP server" desc={st()?.url ? `Running while Ox is open (${st()!.url}). Claude Code connects through \`ox mcp\`.` : "Not running."}>
        <span class="setting-status" classList={{ ok: !!st()?.url }}>
          {st()?.url ? "On" : "Off"}
        </span>
      </Row>
      <Row
        name="Add Ox to Claude Code"
        desc={st()?.claude ? "Registers Ox with Claude Code for this vault's folder (local scope), using the command below." : "Claude Code (claude) was not found. Install it, then run the command below."}
      >
        <button type="button" class="btn small" disabled={!st()?.claude || busy()} onClick={() => void install()}>
          {busy() ? "Adding…" : "Add"}
        </button>
      </Row>
      <div class="settings-code-row">
        <code class="settings-code">{st()?.command ?? ""}</code>
        <button type="button" class="btn small" onClick={() => void navigator.clipboard.writeText(st()?.command ?? "")}>
          Copy
        </button>
      </div>
      <Show when={out()}>
        {(o) => <pre class="settings-output" classList={{ error: !o().ok }}>{o().text}</pre>}
      </Show>
      <Row name="Start Claude Code" desc="In a terminal beside your notes, in the vault folder (terminal:claude). Send the note and selection to it with terminal:send-context.">
        <button type="button" class="btn small" onClick={() => go("terminal:claude")}>
          Start
        </button>
      </Row>
      <Show when={st()?.tools.length}>
        <p class="settings-note">Tools: {st()!.tools.join(", ")}.</p>
      </Show>
    </>
  );
}

function TagsSchemasSection() {
  const [reg, setReg] = createSignal<TagRegistryInfo | null>(null);
  const [schemas, setSchemas] = createSignal<{ schemas: { id: string; file: string; error: string | null }[]; errors: string[] } | null>(null);
  onMount(() => {
    void api.tagRegistry().then(setReg);
    void call("schema.list").then(setSchemas);
  });
  const go = (id: string) => {
    closeModal(false);
    void runCommand(id);
  };
  const open = (path: string) => {
    closeModal(false);
    void openPath(path);
  };
  const dirs = () => config()?.schemas?.dirs?.join(", ") || ".ox/schemas";
  return (
    <>
      <h2>Tags and schemas</h2>
      <Row
        name="Tag registry"
        desc={
          reg()?.present
            ? `${reg()!.tags.length} tags in ${reg()!.path}. Completion offers them first; tags outside their namespaces get a warning.${reg()!.error ? ` Problem: ${reg()!.error}` : ""}`
            : "None, so no tag warnings. Create .ox/tags.yaml from the tags you use, then add descriptions."
        }
      >
        <button type="button" class="btn small" onClick={() => (reg()?.present ? open(reg()!.path) : go("tags:init-registry"))}>
          {reg()?.present ? "Open" : "Create"}
        </button>
      </Row>
      <Row
        name="Schemas"
        desc={`JSON Schema files (YAML or JSON) in ${dirs()}. A note uses one through \`kind: name\` in its frontmatter, or a [[schemas.rules]] folder or tag rule in .ox/config.toml.`}
      >
        <span class="setting-status">{schemas()?.schemas.length ?? 0}</span>
      </Row>
      <For each={schemas()?.schemas ?? []}>
        {(s) => (
          <div class="schema-row">
            <code>{s.id}</code>
            <span class="schema-file">{s.file}</span>
            <Show when={s.error}>
              <span class="schema-error">{s.error}</span>
            </Show>
            <button type="button" class="btn small" onClick={() => open(s.file)}>
              Open
            </button>
          </div>
        )}
      </For>
      <For each={schemas()?.errors ?? []}>{(e) => <div class="schema-error">{e}</div>}</For>
      <Row name="Problems" desc="Every note's frontmatter, schema and tag problems, to jump to.">
        <button type="button" class="btn small" onClick={() => go("problems:vault")}>
          Show
        </button>
      </Row>
    </>
  );
}

function SettingsDialog(props: { initial?: string }) {
  const [section, setSection] = createSignal(props.initial ?? "editor");
  let body!: HTMLDivElement;
  const options = () => allPlugins().filter((p) => p.settings.length && pluginEnabled(p.id));
  const go = (id: string) => {
    setSection(id);
    body.scrollTop = 0;
  };
  const NavButton = (p: { id: string; label: string }) => (
    <button type="button" class="settings-nav-item" classList={{ on: section() === p.id }} data-section={p.id} onClick={() => go(p.id)}>
      {p.label}
    </button>
  );
  onMount(() => document.querySelector<HTMLElement>(`.settings-nav-item[data-section="${section()}"]`)?.focus());
  return (
    <div
      class="settings"
      role="dialog"
      aria-label="Settings"
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          closeModal();
        }
      }}
    >
      <nav class="settings-nav">
        <div class="settings-nav-head">Options</div>
        <NavButton id="editor" label="Editor" />
        <NavButton id="plugins" label="Plugins" />
        <NavButton id="tags" label="Tags and schemas" />
        <NavButton id="agents" label="Claude Code" />
        <NavButton id="files" label="Files and hotkeys" />
        <Show when={options().length}>
          <div class="settings-nav-head">Plugin options</div>
          <For each={options()}>{(p) => <NavButton id={`plugin:${p.id}`} label={p.name} />}</For>
        </Show>
      </nav>
      <div class="settings-body" ref={body}>
        <Switch>
          <Match when={section() === "editor"}>
            <EditorSection />
          </Match>
          <Match when={section() === "plugins"}>
            <PluginsSection open={(id) => go(`plugin:${id}`)} />
          </Match>
          <Match when={section() === "files"}>
            <FilesSection />
          </Match>
          <Match when={section() === "tags"}>
            <TagsSchemasSection />
          </Match>
          <Match when={section() === "agents"}>
            <AgentsSection />
          </Match>
          <Match when={section().startsWith("plugin:")}>
            <Show when={pluginEnabled(section().slice(7))} fallback={<p class="settings-note">This plugin is off. Turn it on under Plugins.</p>}>
              <PluginOptions id={section().slice(7)} />
            </Show>
          </Match>
        </Switch>
      </div>
      <button type="button" class="settings-close" title="Close (Esc)" onClick={() => closeModal()}>
        ×
      </button>
    </div>
  );
}

/** Open Settings at a section: "editor", "plugins", "files" or "plugin:<id>". */
export function showSettings(section?: string) {
  openModal(() => <SettingsDialog initial={section} />, undefined, { cls: "wide" });
}
