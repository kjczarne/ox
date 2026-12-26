// Settings: editor options, plugins (switch on and off, then configure), and the configuration
// files. Every change is written to .ox/config.toml at once (keeping its comments), so the
// file stays the source of truth and can still be edited by hand.

import { createMemo, createRenderEffect, createSignal, For, type JSX, Match, onMount, Show, Switch } from "solid-js";
import { api, call } from "../api";
import { openPath, runCommand, savePerson, saveSettings } from "../actions";
import type { McpStatus, TagRegistryInfo } from "../types";
import type { AgentInfo } from "../plugins/agent/model";
import { allowExtension, extensionFailures, extensions, extensionsStopped, forgetExtension, releaseExtensions, type Extension } from "../extensions";
import { absentPlugins, allPlugins, getPlugin, pluginEnabled, pluginSettings, type SettingSpec } from "../plugins";
import { closeModal, config, features, notify, openModal, theme } from "../state";
import { applyAppearance, COLOR_KEYS, HEADING_KEYS, HEADING_SIZES, parseSize } from "../appearance";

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

/** A field shows the setting's value, except while it is being typed in: the settings are read
 * again whenever a save lands or the file changes, and that must not take back what is being
 * typed. A field left without a change shows the setting again. */
function fieldValue(el: HTMLInputElement | HTMLTextAreaElement, value: () => unknown) {
  const text = () => (value() == null ? "" : String(value()));
  let typed = false;
  createRenderEffect(() => {
    const v = text();
    if (document.activeElement !== el && el.value !== v) el.value = v;
  });
  el.addEventListener("input", () => (typed = true));
  el.addEventListener("blur", () => {
    if (!typed && el.value !== text()) el.value = text();
    typed = false;
  });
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
            ref={(el) => fieldValue(el, () => props.value)}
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
          ref={(el) => fieldValue(el, () => props.value)}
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
          type={s.type === "text" && s.secret ? "password" : "text"}
          autocomplete="off"
          ref={(el) => fieldValue(el, () => props.value)}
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

/** `[tasks]`: what moving a task does to the tasks waiting for it, and the task editor's graph. */
export const TASK_SETTINGS: SettingSpec[] = [
  {
    key: "push_waiting",
    type: "select",
    name: "Moving a task later",
    desc: "What happens to the tasks waiting for it. Keep the gaps moves every task down the chain by as much; use the slack moves each only as far as it must. Shift+drag on the timeline moves one task alone.",
    default: "use_slack",
    options: [
      { value: "off", label: "Moves only that task" },
      { value: "keep_gaps", label: "Keep the gaps" },
      { value: "use_slack", label: "Use the slack" },
    ],
  },
  { key: "graph_depth_before", type: "number", name: "Graph: levels before", desc: "How far back the task editor's graph goes, through what a task waits for; 0 shows every level. Alt+click on the Deadlines graph uses it too.", default: 1, min: 0, max: 20 },
  { key: "graph_depth_after", type: "number", name: "Graph: levels after", desc: "How far forward it goes, through the tasks waiting for it; 0 shows every level.", default: 1, min: 0, max: 20 },
];

function TasksSection() {
  const t = () => (config()?.tasks ?? {}) as Record<string, unknown>;
  return (
    <>
      <h2>Tasks</h2>
      <For each={TASK_SETTINGS}>
        {(s) => (
          <Row name={s.name} desc={s.desc}>
            <SettingControl spec={s} value={t()[s.key] ?? s.default} onChange={(v) => void save({ [`tasks.${s.key}`]: v })} />
          </Row>
        )}
      </For>
    </>
  );
}

const BUILTIN: Record<"light" | "dark", Record<(typeof COLOR_KEYS)[number], string>> = {
  light: { background: "#ffffff", sidebar: "#f3f3f6", text: "#1f1f24", accent: "#5b4bc4", h1: "#1f1f24", h2: "#1f1f24", h3: "#1f1f24", h4: "#1f1f24", h5: "#6a6a75", h6: "#6a6a75" },
  dark: { background: "#1b1b1f", sidebar: "#18181b", text: "#dcdce2", accent: "#9d8df7", h1: "#dcdce2", h2: "#dcdce2", h3: "#dcdce2", h4: "#dcdce2", h5: "#9a9aa6", h6: "#9a9aa6" },
};
const COLOR_NAMES: Record<(typeof COLOR_KEYS)[number], string> = {
  background: "Background",
  sidebar: "Sidebars and status bar",
  text: "Text",
  accent: "Accent (links, tags, selection)",
  h1: "Heading 1",
  h2: "Heading 2",
  h3: "Heading 3",
  h4: "Heading 4",
  h5: "Heading 5",
  h6: "Heading 6",
};

/** `#abc` → `#aabbcc`, which colour inputs need. */
function hex6(c: string): string {
  const h = c.replace(/^#/, "");
  if (h.length === 3 || h.length === 4) return `#${[...h.slice(0, 3)].map((x) => x + x).join("")}`;
  return `#${h.slice(0, 6)}`;
}

/** One heading's size: a number in em (of the note text) or px, and a sample. */
function HeadingSizeRow(props: { k: (typeof HEADING_KEYS)[number] }) {
  const ap = () => config()?.appearance;
  const textPx = () => ap()?.text_size || 16;
  const written = () => ap()?.heading_size?.[props.k] ?? "";
  const cur = () => parseSize(written()) ?? parseSize(HEADING_SIZES[props.k])!;
  const key = `appearance.heading_size.${props.k}`;
  const name = `Heading ${props.k.slice(1)}`;
  const write = (n: number, unit: "em" | "px") => {
    if (!(n > 0)) return;
    const v = unit === "em" ? `${+Math.min(n, 8).toFixed(3)}em` : `${+Math.min(n, 200).toFixed(1)}px`;
    void save({ [key]: v === HEADING_SIZES[props.k] ? null : v });
  };
  const sample = () => (cur().unit === "em" ? `calc(${textPx()}px * ${cur().n})` : `${cur().n}px`);
  return (
    <Row name={name} onReset={written() ? () => void save({ [key]: null }) : undefined}>
      <span class="heading-size">
        <span class={`heading-sample cm-h${props.k.slice(1)}`} style={{ "font-size": `min(${sample()}, 40px)` }} aria-hidden="true">
          Aa
        </span>
        <input
          type="number"
          min={cur().unit === "em" ? 0.1 : 1}
          max={cur().unit === "em" ? 8 : 200}
          step={cur().unit === "em" ? 0.05 : 1}
          value={cur().n}
          aria-label={`${name} size`}
          onChange={(e) => write(e.currentTarget.valueAsNumber, cur().unit)}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <select
          value={cur().unit}
          aria-label={`${name} unit`}
          onChange={(e) => {
            // The same size in the other unit, from the note text's size.
            const unit = e.currentTarget.value as "em" | "px";
            const c = cur();
            if (unit !== c.unit) write(unit === "px" ? Math.round(c.n * textPx()) : Math.round((c.n / textPx()) * 100) / 100, unit);
          }}
        >
          <option value="em">em</option>
          <option value="px">px</option>
        </select>
      </span>
    </Row>
  );
}

function AppearanceSection() {
  const ap = () => config()?.appearance;
  // While a colour picker is open, show the colour without writing the file on every move.
  const preview = (theme: "light" | "dark", key: string, value: string) => {
    const a = ap();
    if (a) applyAppearance({ ...a, [theme]: { ...a[theme], [key]: value } });
  };
  const fontRow = (key: "interface_font" | "text_font" | "mono_font", name: string, desc: string, sample: string, placeholder: string) => (
    <Row name={name} desc={desc} onReset={ap()?.[key] ? () => void save({ [`appearance.${key}`]: null }) : undefined}>
      <span class="font-setting">
        <input
          value={ap()?.[key] ?? ""}
          placeholder={placeholder}
          spellcheck={false}
          aria-label={name}
          onChange={(e) => void save({ [`appearance.${key}`]: e.currentTarget.value.trim() || null })}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
        <span class="font-sample" style={{ "font-family": `var(${sample})` }}>
          Aa Bb 0123
        </span>
      </span>
    </Row>
  );
  return (
    <>
      <h2>Appearance</h2>
      <p class="settings-note">Fonts and colours for this vault, stored under [appearance] in .ox/config.toml. Leave a value empty to keep Ox's own.</p>
      {fontRow("interface_font", "Interface font", "Menus, sidebars, tabs and dialogs.", "--font-ui", "Inter, system-ui")}
      {fontRow("text_font", "Text font", "The text of your notes.", "--font-text", "Inter, system-ui")}
      {fontRow("mono_font", "Code font", "Code blocks, inline code and the source view.", "--font-mono", "JetBrains Mono, monospace")}
      <Row name="Text size" desc="Size of note text in pixels." onReset={ap()?.text_size ? () => void save({ "appearance.text_size": null }) : undefined}>
        <SettingControl
          spec={{ key: "text_size", type: "number", name: "Text size", default: 16, min: 8, max: 48, unit: "px" }}
          value={ap()?.text_size || 16}
          onChange={(v) => void save({ "appearance.text_size": v === 16 ? null : v })}
        />
      </Row>
      <h3 class="settings-sub">Heading sizes</h3>
      <p class="settings-note">In em, relative to the note text (1.6em is 1.6 times its size), or in pixels. Both themes use the same sizes, and HTML and PDF exports follow them.</p>
      <For each={HEADING_KEYS}>{(k) => <HeadingSizeRow k={k} />}</For>
      <h3 class="settings-sub">Colours</h3>
      <p class="settings-note">
        Each theme has its own colours. Shades for hover, borders and selection follow from the ones you pick. The theme on screen now is {theme()}; switch with{" "}
        <button type="button" class="btn small" onClick={() => runCommand("theme:toggle")}>
          Toggle theme
        </button>
      </p>
      <div class="color-table" role="table">
        <div class="color-head" role="row">
          <span />
          <span>Light</span>
          <span>Dark</span>
        </div>
        <For each={COLOR_KEYS}>
          {(key) => (
            <div class="color-row" role="row">
              <span class="color-name">{COLOR_NAMES[key]}</span>
              <For each={["light", "dark"] as const}>
                {(t) => {
                  const value = () => ap()?.[t]?.[key] ?? "";
                  return (
                    <span class="color-cell" classList={{ set: !!value() }}>
                      <input
                        type="color"
                        value={hex6(value() || BUILTIN[t][key])}
                        aria-label={`${COLOR_NAMES[key]}, ${t} theme`}
                        onInput={(e) => preview(t, key, e.currentTarget.value)}
                        onChange={(e) => void save({ [`appearance.${t}.${key}`]: e.currentTarget.value })}
                      />
                      <code>{value() || "default"}</code>
                      <Show when={value()}>
                        <button type="button" class="btn small setting-reset" title="Back to the default" onClick={() => void save({ [`appearance.${t}.${key}`]: null })}>
                          ↺
                        </button>
                      </Show>
                    </span>
                  );
                }}
              </For>
            </div>
          )}
        </For>
      </div>
      <div class="settings-actions">
        <For each={["light", "dark"] as const}>
          {(t) => (
            <button
              type="button"
              class="btn small"
              disabled={!COLOR_KEYS.some((k) => ap()?.[t]?.[k])}
              onClick={() => void save(Object.fromEntries(COLOR_KEYS.map((k) => [`appearance.${t}.${k}`, null])))}
            >
              Reset {t} colours
            </button>
          )}
        </For>
      </div>
    </>
  );
}

function PluginsSection(props: { open: (id: string) => void }) {
  return (
    <>
      <h2>Plugins</h2>
      <p class="settings-note">Optional features. Their switches and settings are stored in .ox/config.toml under [plugins.&lt;name&gt;].</p>
      <For each={allPlugins().filter((p) => !p.outside)}>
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
      <OutsidePlugins open={props.open} />
      <Show when={absentPlugins().length}>
        <h3>Not in this build</h3>
        <p class="settings-note">Left out when this Ox was built. Their settings in .ox/config.toml are kept for builds that have them.</p>
        <For each={absentPlugins()}>
          {(p) => (
            <div class="setting-row plugin-absent" data-plugin={p.id}>
              <div class="setting-info">
                <div class="setting-name">{p.name}</div>
                <div class="setting-desc">{p.description}</div>
              </div>
            </div>
          )}
        </For>
      </Show>
    </>
  );
}

const USES: Record<string, string> = {
  notes: "your notes",
  network: "the network",
  programs: "programs on this computer",
};

/** The vault's own plugins (P22): allowing them on this device, and those that run. */
function OutsidePlugins(props: { open: (id: string) => void }) {
  return (
    <Show when={extensions().length}>
      <h3>From this vault</h3>
      <p class="settings-note">
        Plugins in .ox/extensions/, which come with the vault. One runs only after you allow it on this device, and then with full access: it can read and change every note, use the network and run programs. Allow only what you trust. If a plugin's files change, it stops until you allow it again.
      </p>
      <Show when={extensionsStopped() === "off"}>
        <p class="settings-note extensions-stopped">None run now: Ox was started with --no-extensions.</p>
      </Show>
      <Show when={extensionsStopped() === "held"}>
        <p class="settings-note extensions-stopped">
          They are waiting, because Ox did not finish starting last time. Turn off or stop allowing the one at fault, then{" "}
          <button type="button" class="btn small extensions-release" onClick={() => void releaseExtensions()}>
            Start them
          </button>
        </p>
      </Show>
      {/* By ID, so that a list read again does not close what is open. */}
      <For each={extensions().map((e) => e.id)}>{(id) => <Show when={extensions().find((e) => e.id === id)}>{(e) => <OutsidePlugin e={e()} open={props.open} />}</Show>}</For>
    </Show>
  );
}

function OutsidePlugin(props: { e: Extension; open: (id: string) => void }) {
  const m = () => props.e.manifest;
  const waits = () => props.e.status === "new" || props.e.status === "changed";
  const runs = () => props.e.status === "allowed" || props.e.status === "dev";
  const uses = () => (m()?.uses ?? []).map((u) => USES[u] ?? u);
  const attempt = (p: Promise<unknown>) => p.catch((e) => notify(String(e?.message ?? e), "error"));
  return (
    <div class="setting-row plugin-outside" data-plugin={props.e.id} data-status={props.e.status}>
      <div class="setting-info">
        <div class="setting-name">
          {m()?.name ?? props.e.id}
          <span class="plugin-badge" classList={{ warn: !runs() }}>
            {{ new: "New", changed: "Changed", allowed: "Allowed", dev: "In development", broken: "Has errors" }[props.e.status]}
          </span>
        </div>
        <div class="setting-desc">
          <Show when={m()?.description}>
            <div>{m()!.description}</div>
          </Show>
          <Show when={m()}>
            <div>
              Version {m()!.version}, by {m()!.author}. Licence: {m()!.license}. Its author says it uses {uses().length ? uses().join(", ") : "none of your notes, the network or programs"}.
            </div>
          </Show>
          <div class="plugin-folder">{props.e.folder}</div>
          <Show when={extensionFailures()[props.e.id]}>
            <div class="plugin-error">It failed: {extensionFailures()[props.e.id]}</div>
          </Show>
          <For each={props.e.problems}>
            {(p) => (
              <div classList={{ "plugin-error": !p.warning }}>
                {p.file}
                {p.line ? `:${p.line}` : ""}: {p.message}
              </div>
            )}
          </For>
          <Show when={props.e.readme}>
            <details>
              <summary>README</summary>
              <pre class="plugin-readme">{props.e.readme}</pre>
            </details>
          </Show>
        </div>
      </div>
      <div class="setting-control">
        <Show when={waits()}>
          <button type="button" class="btn small plugin-allow" onClick={() => void attempt(allowExtension(props.e))}>
            Allow with full access
          </button>
        </Show>
        <Show when={runs() && m()?.contributes.settings?.length && pluginEnabled(props.e.id)}>
          <button type="button" class="btn small plugin-options" title={`${m()!.name} options`} onClick={() => props.open(props.e.id)}>
            Options
          </button>
        </Show>
        <Show when={props.e.status === "allowed" || props.e.status === "changed"}>
          <button type="button" class="btn small plugin-forget" title="It will not run on this device until you allow it again. Its folder stays." onClick={() => void attempt(forgetExtension(props.e.id))}>
            Stop allowing
          </button>
        </Show>
        <Show when={runs()}>
          <Toggle
            on={(config()?.plugins?.[props.e.id] as { enabled?: boolean } | undefined)?.enabled !== false}
            label={`Turn ${m()?.name ?? props.e.id} on or off`}
            onChange={(on) => void save({ [`plugins.${props.e.id}.enabled`]: on })}
          />
        </Show>
      </div>
    </div>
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
                desc={s.device ? `${s.desc ? `${s.desc} ` : ""}Kept on this device only, not in the vault.` : s.desc}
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

/** The keys of a person's entry the page edits, with their labels and hints. */
const PERSON_FIELDS: [key: string, name: string, placeholder: string, desc: string][] = [
  ["aliases", "Other names", "Jane, jdoe", "Names they go by in [assignee:: …], separated by commas."],
  ["github", "GitHub login", "janedoe", "Their GitHub items' assignee."],
  ["email", "Address", "jane@example.com", "Joins them to Git and .mailmap."],
  ["team", "Team", "Platform", "For the Team tab and the Deadlines filter."],
  ["capacity", "Hours a week", "30h", "Empty: the Team plugin's default."],
  ["away", "Away", "2026-12-22..2027-01-02, 2026-12-10", "Days and ranges, separated by commas."],
  ["color", "Colour", "#2a9d8f", "For their lines, comments and tasks; empty: one from their name."],
];

/** People (P14): the roster in `[people."Name"]`, edited one entry at a time. */
function PeopleSection() {
  // By name, so a reload of the settings (a save, a change from another device) keeps each
  // entry's inputs, and the one being typed in, rather than drawing them again.
  const names = () => Object.keys(config()?.people ?? {}).sort((a, b) => a.localeCompare(b));
  const entry = (name: string) => (config()?.people?.[name] ?? {}) as Record<string, unknown>;
  const [open, setOpen] = createSignal<string | null>(null);
  /** Remove asks twice, in place (a dialog would close Settings). */
  const [removing, setRemoving] = createSignal<string | null>(null);
  let newName!: HTMLInputElement;
  const add = async () => {
    const name = newName.value.trim();
    if (!name) return;
    if (await savePerson(name, {})) {
      newName.value = "";
      setOpen(name);
    }
  };
  const valueOf = (p: Record<string, unknown>, key: string) => {
    const v = p[key];
    return Array.isArray(v) ? v.join(", ") : typeof v === "string" ? v : "";
  };
  return (
    <>
      <h2>People</h2>
      <p class="settings-note">
        Your teammates, for tasks with <code>[assignee:: …]</code>: the names they go by, their GitHub login, their team and their hours. They are kept in <code>.ox/config.toml</code> as <code>[people."Name"]</code>, so
        they travel with the vault.
      </p>
      <div class="people-list">
        <For each={names()} fallback={<p class="settings-note">Nobody yet.</p>}>
          {(name) => (
            <div class="person-entry" classList={{ open: open() === name }}>
              <button type="button" class="person-head" aria-expanded={open() === name} onClick={() => setOpen(open() === name ? null : name)}>
                <span class="person-name">{name}</span>
                <span class="person-detail">{[entry(name).team, entry(name).github && `@${entry(name).github}`, entry(name).capacity].filter(Boolean).join(" · ")}</span>
              </button>
              <Show when={open() === name}>
                <div class="person-fields">
                  <Row name="Name" desc="Renaming changes this entry only; tasks keep the names written on them.">
                    <input
                      type="text"
                      value={name}
                      spellcheck={false}
                      aria-label="Name"
                      onChange={(e) => {
                        const v = e.currentTarget.value.trim();
                        if (v && v !== name) void savePerson(name, {}, { rename: v }).then((ok) => ok && setOpen(v));
                      }}
                    />
                  </Row>
                  <For each={PERSON_FIELDS}>
                    {([key, label, placeholder, desc]) => (
                      <Row name={label} desc={desc}>
                        <input
                          type="text"
                          data-person-key={key}
                          ref={(el) => fieldValue(el, () => valueOf(entry(name), key))}
                          placeholder={placeholder}
                          spellcheck={false}
                          aria-label={label}
                          onChange={(e) => void savePerson(name, { [key]: e.currentTarget.value })}
                          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                        />
                      </Row>
                    )}
                  </For>
                  <div class="person-actions">
                    <button
                      type="button"
                      class="btn danger"
                      onClick={() => {
                        if (removing() !== name) return setRemoving(name);
                        setRemoving(null);
                        void savePerson(name, {}, { remove: true });
                      }}
                      onBlur={() => setRemoving(null)}
                    >
                      {removing() === name ? `Take ${name} off the list? Tasks keep their names. Click again` : `Remove ${name}`}
                    </button>
                  </div>
                </div>
              </Show>
            </div>
          )}
        </For>
      </div>
      <div class="person-add">
        <input ref={newName} type="text" placeholder="Add someone: their name" spellcheck={false} aria-label="New person's name" onKeyDown={(e) => e.key === "Enter" && void add()} />
        <button type="button" class="btn" onClick={() => void add()}>
          Add
        </button>
      </div>
    </>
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

function AgentsSection(props: { open?: (section: string) => void }) {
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
  const [ollama, setOllama] = createSignal<{ ok: boolean; text: string } | null>(null);
  const agentOn = () => pluginEnabled("agent");
  const checkOllama = async () => {
    setOllama(null);
    try {
      const r = await api.agentModels(pluginSettings("agent").url);
      setOllama({ ok: true, text: r.models.length ? `Reachable. Models: ${r.models.join(", ")}` : "Reachable, but no models yet: ollama pull qwen3" });
    } catch (e) {
      setOllama({ ok: false, text: String((e as Error)?.message ?? e) });
    }
  };
  const [harnesses, setHarnesses] = createSignal<AgentInfo[]>([]);
  const [checked, setChecked] = createSignal<Record<string, { ok: boolean; text: string }>>({});
  const loadHarnesses = async () => {
    try {
      setHarnesses((await api.agentAgents()).agents);
    } catch {
      setHarnesses([]);
    }
  };
  const checkHarness = async (id: string) => {
    setChecked((c) => ({ ...c, [id]: { ok: true, text: "Starting…" } }));
    try {
      const r = await api.agentCheck(id);
      const more = r.load || r.resume ? "; goes on with earlier conversations" : "; cannot go on with earlier conversations";
      setChecked((c) => ({ ...c, [id]: { ok: true, text: `${r.name}${r.version ? ` ${r.version}` : ""} answers (ACP ${r.protocol ?? "?"}${more}).` } }));
    } catch (e) {
      setChecked((c) => ({ ...c, [id]: { ok: false, text: String((e as Error)?.message ?? e) } }));
    }
  };
  const [newId, setNewId] = createSignal("");
  const [newName, setNewName] = createSignal("");
  const [newLine, setNewLine] = createSignal("");
  const addHarness = async () => {
    const id = newId().trim().toLowerCase();
    const [command, ...args] = newLine().trim().split(/\s+/);
    if (!/^[a-z0-9-]+$/.test(id) || !command) {
      setChecked((c) => ({ ...c, _add: { ok: false, text: "Give an ID (letters, digits and dashes) and a command line." } }));
      return;
    }
    await save({
      [`plugins.agent.agents.${id}.name`]: newName().trim() || id,
      [`plugins.agent.agents.${id}.command`]: command,
      [`plugins.agent.agents.${id}.args`]: args,
    });
    setNewId("");
    setNewName("");
    setNewLine("");
    setChecked((c) => ({ ...c, _add: { ok: true, text: "" } }));
    await loadHarnesses();
  };
  const removeHarness = async (id: string) => {
    await save({ [`plugins.agent.agents.${id}`]: null });
    await loadHarnesses();
  };
  onMount(() => {
    if (agentOn()) void checkOllama();
    void loadHarnesses();
  });
  return (
    <>
      <h2>Agents</h2>
      <p class="settings-note">
        Work with an AI agent on this vault in the Agent panel, with Ox's own agent on a local model in Ollama, or with a harness such as Hermes, Claude Code or
        OpenCode, which Ox starts and talks to over the Agent Client Protocol. Claude Code also runs in a terminal beside your notes. All of them use the same note
        tools.
      </p>
      <h3 class="settings-sub">Ollama (Agent chat panel)</h3>
      <Row name="Agent chat" desc={agentOn() ? "A chat panel in the right sidebar (agent:show). Model, address and permissions are in its options." : "The Agent chat plugin is off."}>
        <Show
          when={agentOn()}
          fallback={
            <button type="button" class="btn small" onClick={() => void save({ "plugins.agent.enabled": true })}>
              Turn on
            </button>
          }
        >
          <button type="button" class="btn small" onClick={() => props.open?.("plugin:agent")}>
            Options
          </button>
          <button type="button" class="btn small" onClick={() => go("agent:show")}>
            Open chat
          </button>
        </Show>
      </Row>
      <Show when={agentOn()}>
        <Row name="Ollama" desc={ollama()?.text ?? "Checking…"}>
          <span class="setting-status" classList={{ ok: !!ollama()?.ok }}>
            {ollama() ? (ollama()!.ok ? "On" : "Off") : "…"}
          </span>
          <button type="button" class="btn small" onClick={() => void checkOllama()}>
            Check
          </button>
        </Row>
      </Show>
      <Show when={features().harnesses !== false}>
        <h3 class="settings-sub">Harnesses (Agent panel)</h3>
        <p class="settings-note">
          Harnesses run on this computer, in the vault's folder, with their own tools and sign-in, and with Ox's note tools added. Each asks you in Ox before it
          changes a file. They are this computer's own: added here, they are kept in ~/.config/ox/device.toml, not in the vault.
        </p>
        <Show when={agentOn()}>
          <Row name="New conversations with" desc="The first conversation is with this agent, and it comes first when New asks which agent.">
            <select value={String(pluginSettings("agent").agent || "ollama")} aria-label="New conversations with" onChange={(e) => void save({ "plugins.agent.agent": e.currentTarget.value })}>
              <For each={harnesses().filter((a) => a.found)}>{(a) => <option value={a.id}>{a.name}</option>}</For>
            </select>
          </Row>
        </Show>
        <For each={harnesses().filter((a) => a.kind !== "builtin")}>
          {(a) => (
            <Row
              name={a.name}
              desc={
                checked()[a.id]?.text ??
                (a.found ? `${a.command} · ${a.sandbox || "Notes-only conversations run in a sandbox that hides the vault."}` : a.hint)
              }
            >
              <span class="setting-status" classList={{ ok: a.found && checked()[a.id]?.ok !== false }}>
                {a.found ? "Found" : "Not found"}
              </span>
              <Show when={a.found}>
                <button type="button" class="btn small" onClick={() => void checkHarness(a.id)}>
                  Check
                </button>
              </Show>
              <Show when={a.kind === "custom"}>
                <button type="button" class="btn small" onClick={() => void removeHarness(a.id)}>
                  Remove
                </button>
              </Show>
            </Row>
          )}
        </For>
        <Row name="Add a harness" desc={checked()._add?.text || "Any program that speaks ACP on its standard input and output, e.g. ID gemini, command line: gemini --experimental-acp."}>
          <input type="text" class="setting-agent-field" placeholder="ID" aria-label="Harness ID" spellcheck={false} value={newId()} onInput={(e) => setNewId(e.currentTarget.value)} />
          <input type="text" class="setting-agent-field" placeholder="Name" aria-label="Harness name" value={newName()} onInput={(e) => setNewName(e.currentTarget.value)} />
          <input
            type="text"
            class="setting-agent-line"
            placeholder="Command line"
            aria-label="Harness command line"
            spellcheck={false}
            value={newLine()}
            onInput={(e) => setNewLine(e.currentTarget.value)}
            onKeyDown={(e) => e.key === "Enter" && void addHarness()}
          />
          <button type="button" class="btn small" onClick={() => void addHarness()}>
            Add
          </button>
        </Row>
      </Show>
      <h3 class="settings-sub">Claude Code</h3>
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
        <NavButton id="appearance" label="Appearance" />
        <NavButton id="tasks" label="Tasks" />
        <NavButton id="plugins" label="Plugins" />
        <NavButton id="tags" label="Tags and schemas" />
        <NavButton id="people" label="People" />
        <NavButton id="agents" label="Agents" />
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
          <Match when={section() === "appearance"}>
            <AppearanceSection />
          </Match>
          <Match when={section() === "tasks"}>
            <TasksSection />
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
          <Match when={section() === "people"}>
            <PeopleSection />
          </Match>
          <Match when={section() === "agents"}>
            <AgentsSection open={go} />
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

/** Open Settings at a section: "editor", "tasks", "plugins", "files", "people" or "plugin:<id>". */
export function showSettings(section?: string) {
  openModal(() => <SettingsDialog initial={section} />, undefined, { cls: "wide" });
}
