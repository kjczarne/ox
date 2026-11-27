// Settings: editor options, plugins (switch on and off, then configure), and the configuration
// files. Every change is written to .ox/config.toml at once (keeping its comments), so the
// file stays the source of truth and can still be edited by hand.

import { createMemo, createSignal, For, type JSX, Match, onMount, Show, Switch } from "solid-js";
import { runCommand, saveSettings } from "../actions";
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
