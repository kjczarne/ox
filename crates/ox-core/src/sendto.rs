//! Send a note to a program (proposal 12). A note's frontmatter keeps a program's options as a
//! mapping under the program's name:
//!
//! ```yaml
//! pandoc:
//!   to: revealjs
//!   standalone: true
//!   V: {theme: white, progress: true}
//!   output: "${this.stem}.html"
//! ```
//!
//! and `ox send-to pandoc Talk`, the app's `sendto:run` and agents' `send_to` run
//! `pandoc --to revealjs --standalone -V theme=white -V progress=true --output Talk.html Talk.md`
//! in the note's folder, as one would by hand next to the note. The program reads the note as
//! it is.
//!
//! Only programs the Send to plugin allows run (`[plugins.sendto]`: `allowed`, a program's own
//! table, or `allow_all`), wherever the request comes from. The app and agents also need this
//! device's approval of each new or changed command line, kept in `.ox/sendto.json` (the
//! device's folder where there is one) and never committed; the command line needs none, as
//! the person typed it.
//!
//! While the Quarto plugin is on (proposal 13), `quarto` is allowed and runs `quarto render`
//! (`[plugins.quarto] command` names another program), with or without a `quarto:` key: Quarto
//! reads its options from the frontmatter itself. It may also render a whole Quarto project,
//! `quarto render` in the folder holding `_quarto.yml` (`plan_project`).
//!
//! A program like that, which runs on a note with no key in its frontmatter, is offered for
//! every Markdown note (`every_note`): Quarto's, and any program whose table says
//! `every_note = true`. A note lists them after the programs it names, when they are installed,
//! so the app can offer all of them (`programs`); `program: false` leaves one out for a note.
//!
//! While the Lint plugin is on (proposal 17), its linter is two such programs: `lint`, and
//! `lint-fix` with the linter's fix arguments (run by name, not offered). They run at the
//! vault's root with the note's vault path (`at_root`), so the linter finds the vault's config
//! files, and this device approves them once for every note (`ask_once`): for the command and
//! its arguments. The same approval covers the linter run on a folder in a terminal
//! (`plan_folder`).

use crate::config::Config;
use crate::index::{FileKind, hash_bytes};
use crate::vault::Vault;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value as J;
use serde_yaml_ng::{Mapping, Value as Y};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The record of approvals in the vault, when the device has no folder of its own.
pub const FILE: &str = ".ox/sendto.json";
/// Seconds a program may run for, from the app or an agent, unless its settings say otherwise.
pub const DEFAULT_TIMEOUT: u64 = 300;
/// The most of a program's output and errors kept, from the end.
#[cfg(feature = "desktop")]
const TAIL: usize = 64 * 1024;
/// Approvals kept.
const KEEP: usize = 500;
/// Seconds the linter may run for, unless the Lint plugin's options say otherwise.
pub const LINT_TIMEOUT: u64 = 30;
/// The variables a value may use, for error messages.
const KNOWN: &str =
    "this.stem, this.name, this.ext, this.path, this.folder, vault, today, this.<frontmatter key>";

static LOCK: Mutex<()> = Mutex::new(());

/// Why a note was not sent, with a code the RPC passes on.
#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    pub code: &'static str,
    pub message: String,
}

impl Problem {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Problem {
            code,
            message: message.into(),
        }
    }
}

fn invalid(message: impl Into<String>) -> Problem {
    Problem::new("invalid", message)
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Problem {}

impl From<crate::vault::Error> for Problem {
    fn from(e: crate::vault::Error) -> Self {
        Problem::new(e.code(), e.to_string())
    }
}

// ---------------------------------------------------------------------------------------------
// Settings

/// A program's own settings: `[plugins.sendto.programs.<name>]`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProgramSettings {
    /// What to run (a name on `PATH` or a full path); the program's name when not set.
    pub command: Option<String>,
    /// Arguments before the options (`["render"]` for Quarto).
    pub args: Vec<String>,
    /// Seconds, from the app and agents.
    pub timeout: Option<u64>,
    /// It runs on any Markdown note with no frontmatter key, and is offered for every note
    /// (`every_note = true`; Quarto's, while its plugin is on).
    pub every_note: bool,
    /// How it is offered when a note is sent (`title`), such as "Render with Quarto".
    pub title: Option<String>,
    /// It runs at the vault's root and is given the note's vault path (`at_root = true`),
    /// rather than in the note's folder with its file name.
    pub at_root: bool,
    /// On a note without options of its own, it is approved once for every note
    /// (`ask_once = true`): for its command and arguments, whatever the note.
    pub ask_once: bool,
    /// Run by name only, not offered when a note is sent (`hidden = true`; the linter's fix).
    pub hidden: bool,
    /// Its paths are globs (markdownlint-cli2's): a note is given as `:path`, which it takes
    /// literally, and a folder as `folder/**/*.md`. Set by the Lint plugin's preset.
    pub globs: bool,
    /// The note's file goes straight after its own arguments, before the note's options
    /// (`file_first = true`). Quarto's: `quarto render [input] [args...]` takes its input
    /// first, and with an option before it renders nothing and still exits 0.
    pub file_first: bool,
}

/// A linter the Lint plugin knows (`[plugins.lint] preset`): what it runs, and how it fixes.
struct LintPreset {
    command: &'static str,
    args: &'static [&'static str],
    fix: &'static [&'static str],
    globs: bool,
}

fn lint_preset(name: &str) -> LintPreset {
    match name {
        // Quarto's flavour: a braced code cell (```{python}) is a cell with a language, which
        // the standard flavour flags (MD040) and its fix breaks (```text {python}).
        "rumdl" => LintPreset {
            command: "rumdl",
            args: &["check", "--color", "never", "--flavor", "quarto"],
            fix: &["check", "--fix", "--color", "never", "--flavor", "quarto"],
            globs: false,
        },
        "other" => LintPreset {
            command: "",
            args: &[],
            fix: &[],
            globs: false,
        },
        _ => LintPreset {
            command: "markdownlint-cli2",
            args: &[],
            fix: &["--fix"],
            globs: true,
        },
    }
}

/// Words as a shell splits them, for arguments typed in one line: spaces between them, quotes
/// (`'…'` or `"…"`) keeping spaces, a backslash keeping the next character.
pub fn split_words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut word = false;
    let mut quote: Option<char> = None;
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) if c == q => quote = None,
            Some('"') if c == '\\' => cur.extend(chars.next()),
            Some(_) => cur.push(c),
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                word = true;
            }
            None if c == '\\' => {
                cur.extend(chars.next());
                word = true;
            }
            None if c.is_whitespace() => {
                if word {
                    out.push(std::mem::take(&mut cur));
                    word = false;
                }
            }
            None => {
                cur.push(c);
                word = true;
            }
        }
    }
    if word {
        out.push(cur);
    }
    out
}

/// The Send to plugin's settings, `[plugins.sendto]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    /// Any program named by a key may run.
    pub allow_all: bool,
    /// The programs that may run (`allowed`, one per line); Pandoc unless set.
    pub allowed: Vec<String>,
    pub programs: BTreeMap<String, ProgramSettings>,
}

fn split_names(s: &str) -> Vec<String> {
    s.split(['\n', ','])
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .collect()
}

fn json_text(v: &J) -> Option<String> {
    match v {
        J::String(s) => Some(s.clone()),
        J::Number(n) => Some(n.to_string()),
        J::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn settings(cfg: &Config) -> Settings {
    let p = cfg.plugins.get("sendto");
    let get = |k: &str| p.and_then(|p| p.get(k));
    let allowed = match get("allowed") {
        None => vec!["pandoc".to_string()],
        Some(J::String(s)) => split_names(s),
        Some(J::Array(a)) => a
            .iter()
            .filter_map(J::as_str)
            .flat_map(split_names)
            .collect(),
        Some(_) => vec![],
    };
    let mut programs = BTreeMap::new();
    if let Some(J::Object(m)) = get("programs") {
        for (name, t) in m {
            let command = t
                .get("command")
                .and_then(J::as_str)
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_string);
            let args = match t.get("args") {
                Some(J::Array(a)) => a.iter().filter_map(json_text).collect(),
                Some(J::String(s)) if !s.is_empty() => vec![s.clone()],
                _ => vec![],
            };
            let timeout = t.get("timeout").and_then(J::as_u64).filter(|&s| s > 0);
            let every_note = t.get("every_note").and_then(J::as_bool).unwrap_or(false);
            let title = t
                .get("title")
                .and_then(J::as_str)
                .map(str::trim)
                .filter(|c| !c.is_empty())
                .map(str::to_string);
            let flag = |k: &str| t.get(k).and_then(J::as_bool).unwrap_or(false);
            programs.insert(
                name.clone(),
                ProgramSettings {
                    command,
                    args,
                    timeout,
                    every_note,
                    title,
                    at_root: flag("at_root"),
                    ask_once: flag("ask_once"),
                    hidden: flag("hidden"),
                    globs: false,
                    file_first: flag("file_first"),
                },
            );
        }
    }
    let mut allowed = allowed;
    // The Quarto plugin: `quarto render`, unless the vault gives quarto a table of its own; on
    // any note, with or without a `quarto:` key.
    let quarto = cfg.plugins.get("quarto");
    if quarto
        .and_then(|q| q.get("enabled"))
        .and_then(J::as_bool)
        .unwrap_or(true)
    {
        if !allowed.iter().any(|a| a == "quarto") {
            allowed.push("quarto".into());
        }
        let q = programs
            .entry("quarto".to_string())
            .or_insert_with(|| ProgramSettings {
                command: quarto
                    .and_then(|q| q.get("command"))
                    .and_then(J::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_string),
                args: vec!["render".into()],
                timeout: quarto
                    .and_then(|q| q.get("timeout"))
                    .and_then(J::as_u64)
                    .filter(|&s| s > 0),
                ..Default::default()
            });
        q.every_note = true;
        q.file_first = true;
        q.title.get_or_insert_with(|| "Render with Quarto".into());
    }
    // The Lint plugin: its linter on any Markdown note as `lint`, and with its fix arguments as
    // `lint-fix`, unless the vault gives them tables of their own.
    let lint = cfg.plugins.get("lint");
    let lget = |k: &str| lint.and_then(|l| l.get(k));
    if lget("enabled").and_then(J::as_bool).unwrap_or(true) {
        let preset = lint_preset(lget("preset").and_then(J::as_str).unwrap_or(""));
        let text = |k: &str| {
            lget(k)
                .and_then(J::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty())
        };
        let words = |k: &str, default: &[&str]| match text(k) {
            Some(t) => split_words(t),
            None => default.iter().map(|a| a.to_string()).collect(),
        };
        let command = text("command").unwrap_or(preset.command).to_string();
        let timeout = lget("timeout")
            .and_then(J::as_u64)
            .filter(|&s| s > 0)
            .unwrap_or(LINT_TIMEOUT);
        for (name, args, title, hidden) in [
            ("lint", words("args", preset.args), "Lint the note", false),
            (
                "lint-fix",
                words("fix_args", preset.fix),
                "Fix the note's lint problems",
                true,
            ),
        ] {
            if !allowed.iter().any(|a| a == name) {
                allowed.push(name.into());
            }
            programs
                .entry(name.to_string())
                .or_insert_with(|| ProgramSettings {
                    command: Some(command.clone()),
                    args,
                    timeout: Some(timeout),
                    every_note: true,
                    title: Some(title.into()),
                    at_root: true,
                    ask_once: true,
                    hidden,
                    globs: preset.globs,
                    file_first: false,
                });
        }
    }
    Settings {
        enabled: get("enabled").and_then(J::as_bool).unwrap_or(true),
        allow_all: get("allow_all").and_then(J::as_bool).unwrap_or(false),
        allowed,
        programs,
    }
}

/// A program's name as a frontmatter key may give it: no folders, nothing that reads as an
/// option.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && !n.starts_with(['-', '.'])
        && n.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '+'))
}

impl Settings {
    /// Listed by name, or given a table of its own.
    pub fn listed(&self, name: &str) -> bool {
        self.allowed.iter().any(|a| a == name) || self.programs.contains_key(name)
    }

    pub fn allows(&self, name: &str) -> bool {
        valid_name(name) && (self.allow_all || self.listed(name))
    }

    /// It runs on a note with no key in its frontmatter.
    pub fn every_note(&self, name: &str) -> bool {
        self.programs.get(name).is_some_and(|p| p.every_note)
    }

    pub fn check(&self, program: &str) -> Result<(), Problem> {
        if !self.enabled {
            return Err(Problem::new(
                "off",
                "The Send to plugin is off in this vault (Settings → Plugins)",
            ));
        }
        if !valid_name(program) {
            return Err(invalid(format!("`{program}` is not a program's name")));
        }
        if !self.allows(program) {
            return Err(Problem::new("not_allowed", not_allowed(program)));
        }
        Ok(())
    }
}

fn not_allowed(program: &str) -> String {
    format!(
        "{program} is not one of the programs notes may be sent to: add it to Send to's programs \
         (Settings → Plugin options → Send to, or `allowed` under [plugins.sendto] in \
         .ox/config.toml), or turn on Allow all"
    )
}

// ---------------------------------------------------------------------------------------------
// Options to arguments

fn untag(y: &Y) -> &Y {
    match y {
        Y::Tagged(t) => untag(&t.value),
        y => y,
    }
}

fn scalar_text(y: &Y) -> Option<String> {
    match untag(y) {
        Y::String(s) => Some(s.clone()),
        Y::Number(n) => Some(n.to_string()),
        Y::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

fn parent(path: &str) -> &str {
    path.rfind('/').map(|i| &path[..i]).unwrap_or("")
}

fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

/// What `${…}` may name in a note's options.
pub struct Vars<'a> {
    /// The note's vault path.
    pub path: &'a str,
    pub root: &'a Path,
    pub frontmatter: &'a Mapping,
    /// `YYYY-MM-DD`.
    pub today: String,
}

impl Vars<'_> {
    fn get(&self, name: &str) -> Option<String> {
        let file = self.path.rsplit('/').next().unwrap_or(self.path);
        let (stem, ext) = match file.rfind('.') {
            Some(i) if i > 0 => (&file[..i], &file[i + 1..]),
            _ => (file, ""),
        };
        Some(match name {
            "this.stem" => stem.to_string(),
            "this.name" => file.to_string(),
            "this.ext" => ext.to_string(),
            "this.path" => self.path.to_string(),
            "this.folder" => parent(self.path).to_string(),
            "vault" => self.root.to_string_lossy().into_owned(),
            "today" => self.today.clone(),
            _ => {
                let key = name.strip_prefix("this.")?;
                return self.frontmatter.get(key).and_then(scalar_text);
            }
        })
    }
}

/// Fill in `${…}` (`$${` is a literal `${`), and start a value beginning with `~/` in the home
/// folder. `at` names the option, for errors.
pub fn interpolate(s: &str, vars: &Vars, at: &str) -> Result<String, Problem> {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('$') {
        out.push_str(&rest[..i]);
        let from = &rest[i..];
        if let Some(after) = from.strip_prefix("$${") {
            out.push_str("${");
            rest = after;
        } else if let Some(body) = from.strip_prefix("${") {
            let Some(end) = body.find('}') else {
                return Err(invalid(format!("{at}: `${{` without its closing `}}`")));
            };
            let name = body[..end].trim();
            match vars.get(name) {
                Some(v) => out.push_str(&v),
                None => {
                    return Err(invalid(format!(
                        "{at}: no variable ${{{name}}} (there are {KNOWN})"
                    )));
                }
            }
            rest = &body[end + 1..];
        } else {
            out.push('$');
            rest = &from[1..];
        }
    }
    out.push_str(rest);
    if let Some(r) = out.strip_prefix("~/")
        && let Some(h) = home()
    {
        return Ok(h.join(r).to_string_lossy().into_owned());
    }
    Ok(out)
}

fn value(y: &Y, vars: &Vars, at: &str) -> Result<String, Problem> {
    match untag(y) {
        Y::String(s) => interpolate(s, vars, at),
        other => scalar_text(other).ok_or_else(|| invalid(format!("{at}: not a plain value"))),
    }
}

/// The program's options as arguments, in the order written, and the output file named by
/// `output` or `o` (as written, variables filled in).
pub fn arguments(
    program: &str,
    opts: &Y,
    vars: &Vars,
) -> Result<(Vec<String>, Option<String>), Problem> {
    let map = match untag(opts) {
        Y::Null | Y::Bool(true) => return Ok((vec![], None)),
        Y::Mapping(m) => m,
        _ => {
            return Err(invalid(format!(
                "`{program}:` in the frontmatter should hold its options, as in `{program}: {{to: html}}`"
            )));
        }
    };
    let mut args = Vec::new();
    let mut output = None;
    for (k, v) in map {
        let key = scalar_text(k).unwrap_or_default();
        let key = key.trim();
        if key.trim_start_matches('-').is_empty() {
            return Err(invalid(format!("{program}: an option without a name")));
        }
        let flag = if key.starts_with('-') {
            key.to_string()
        } else if key.chars().count() == 1 {
            format!("-{key}")
        } else {
            format!("--{key}")
        };
        let at = format!("{program}.{key}");
        match untag(v) {
            Y::Null | Y::Bool(false) => {}
            Y::Bool(true) => args.push(flag),
            Y::Sequence(items) => {
                for (i, item) in items.iter().enumerate() {
                    match untag(item) {
                        Y::Null | Y::Bool(false) => {}
                        Y::Bool(true) => args.push(flag.clone()),
                        Y::Sequence(_) | Y::Mapping(_) => {
                            return Err(invalid(format!(
                                "{at}[{i}]: a list or mapping inside a list cannot be an option's value"
                            )));
                        }
                        item => {
                            let val = value(item, vars, &format!("{at}[{i}]"))?;
                            args.push(flag.clone());
                            args.push(val);
                        }
                    }
                }
            }
            Y::Mapping(m) => {
                for (mk, mv) in m {
                    let name = scalar_text(mk).unwrap_or_default();
                    let at = format!("{at}.{name}");
                    match untag(mv) {
                        Y::Null => {
                            args.push(flag.clone());
                            args.push(name.clone());
                        }
                        Y::Mapping(_) => {
                            return Err(invalid(format!(
                                "{at}: options nest two levels at most (`-V key=value`)"
                            )));
                        }
                        Y::Sequence(items) => {
                            for (i, item) in items.iter().enumerate() {
                                if matches!(untag(item), Y::Sequence(_) | Y::Mapping(_)) {
                                    return Err(invalid(format!(
                                        "{at}[{i}]: a list or mapping cannot be a value here"
                                    )));
                                }
                                let val = value(item, vars, &format!("{at}[{i}]"))?;
                                args.push(flag.clone());
                                args.push(format!("{name}={val}"));
                            }
                        }
                        mv => {
                            let val = value(mv, vars, &at)?;
                            args.push(flag.clone());
                            args.push(format!("{name}={val}"));
                        }
                    }
                }
            }
            v => {
                let val = value(v, vars, &at)?;
                if matches!(key.trim_start_matches('-'), "output" | "o") {
                    output = Some(val.clone());
                }
                args.push(flag);
                args.push(val);
            }
        }
    }
    Ok((args, output))
}

/// An argument as a POSIX shell would need it written, for showing a command line.
pub fn quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_./=:,+@%".contains(c))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

// ---------------------------------------------------------------------------------------------
// Planning a run

/// A note sent to a program, ready to run.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Invocation {
    /// The note's vault path.
    pub note: String,
    /// The frontmatter key.
    pub program: String,
    /// What runs.
    pub command: String,
    /// Its arguments: the program's own, the options, any extra, the note's file name.
    pub args: Vec<String>,
    /// The note's folder.
    pub cwd: PathBuf,
    /// The file `output` (or `o`) names, from the note's folder.
    pub output: Option<PathBuf>,
    /// The command line, quoted as a shell would need it.
    pub line: String,
    /// What an approval is for: the program, command, folder and arguments (without the
    /// note's, for a program approved once for every note).
    pub hash: String,
    /// Where the approval is kept: the note's path, or "" for every note (`ask_once`).
    pub scope: String,
    /// Seconds, from the app and agents.
    pub timeout: u64,
}

/// The note's frontmatter, its keys in the order written (the index's JSON sorts them).
fn frontmatter(v: &Vault, path: &str) -> Result<Mapping, Problem> {
    if FileKind::from_path(path) != FileKind::Markdown {
        return Err(invalid(format!(
            "{path}: only Markdown notes can be sent to a program"
        )));
    }
    let r = v.read(path)?;
    let Some((ys, ye, _, _)) = crate::parse::find_frontmatter(&r.content) else {
        return Ok(Mapping::new());
    };
    let y: Y = serde_yaml_ng::from_str(&r.content[ys..ye])
        .map_err(|e| invalid(format!("{path}: its frontmatter is not valid YAML: {e}")))?;
    match untag(&y) {
        Y::Mapping(m) => Ok(m.clone()),
        Y::Null => Ok(Mapping::new()),
        _ => Err(invalid(format!("{path}: its frontmatter is not a mapping"))),
    }
}

fn build(
    root: &Path,
    path: &str,
    program: &str,
    opts: &Y,
    fm: &Mapping,
    s: &Settings,
    extra: &[String],
) -> Result<Invocation, Problem> {
    if matches!(untag(opts), Y::Bool(false)) {
        return Err(Problem::new(
            "no_options",
            format!("{path} says `{program}: false`"),
        ));
    }
    let vars = Vars {
        path,
        root,
        frontmatter: fm,
        today: Vault::today().format("%Y-%m-%d").to_string(),
    };
    let own = s.programs.get(program).cloned().unwrap_or_default();
    let (command, mut args) = command_of(program, &own, &vars)?;
    let (options, output) = arguments(program, opts, &vars)?;
    // Approved once for every note when the note adds nothing to the command line.
    let once = own.ask_once && options.is_empty() && extra.is_empty();
    let mut after: Vec<String> = options;
    after.extend(extra.iter().cloned());
    let approved: Vec<String> = args.iter().chain(&after).cloned().collect();
    let note = if own.at_root {
        path
    } else {
        path.rsplit('/').next().unwrap_or(path)
    };
    let file = if own.globs {
        format!(":{note}")
    } else if note.starts_with('-') {
        format!("./{note}")
    } else {
        note.to_string()
    };
    if own.file_first {
        args.push(file);
        args.extend(after);
    } else {
        args.extend(after);
        args.push(file);
    }
    let cwd = if own.at_root {
        root.to_path_buf()
    } else {
        root.join(parent(path))
    };
    let output = output.map(|o| cwd.join(o));
    let line = line_of(&command, &args);
    let hash = hash_of(
        program,
        &command,
        &cwd,
        if once { &approved } else { &args },
    );
    Ok(Invocation {
        note: path.to_string(),
        program: program.to_string(),
        command,
        args,
        cwd,
        output,
        line,
        hash,
        scope: if once {
            String::new()
        } else {
            path.to_string()
        },
        timeout: own.timeout.unwrap_or(DEFAULT_TIMEOUT),
    })
}

/// What runs and its own arguments, with the note's variables.
fn command_of(
    program: &str,
    own: &ProgramSettings,
    vars: &Vars,
) -> Result<(String, Vec<String>), Problem> {
    let command = match &own.command {
        Some(c) => interpolate(c, vars, &format!("programs.{program}.command"))?,
        None => program.to_string(),
    };
    if command.trim().is_empty() {
        return Err(Problem::new(
            "no_command",
            format!("{program} has no command to run: {}", setting_hint(program)),
        ));
    }
    let args = own
        .args
        .iter()
        .map(|a| interpolate(a, vars, &format!("programs.{program}.args")))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((command, args))
}

/// Where a program's command is set.
fn setting_hint(program: &str) -> String {
    if program == "lint" || program == "lint-fix" {
        "set the linter's command in Settings → Plugin options → Lint (a full path if it is not \
         on the app's PATH)"
            .to_string()
    } else {
        format!(
            "set `command` under [plugins.sendto.programs.{program}] in .ox/config.toml to its \
             full path"
        )
    }
}

fn line_of(command: &str, args: &[String]) -> String {
    std::iter::once(command)
        .chain(args.iter().map(String::as_str))
        .map(quote)
        .collect::<Vec<_>>()
        .join(" ")
}

fn hash_of(program: &str, command: &str, cwd: &Path, args: &[String]) -> String {
    hash_bytes(
        serde_json::to_string(&(program, command, cwd, args))
            .unwrap_or_default()
            .as_bytes(),
    )
}

/// Send the note at `path` (a vault path) to `program`, with `extra` arguments after its
/// options. Checks that the program is allowed; not whether it is approved.
pub fn plan(v: &Vault, path: &str, program: &str, extra: &[String]) -> Result<Invocation, Problem> {
    let s = settings(&v.config());
    s.check(program)?;
    let fm = frontmatter(v, path)?;
    let none = Y::Null;
    let opts = match fm.get(program) {
        Some(o) => o,
        None if s.every_note(program) => &none,
        None => {
            return Err(Problem::new(
                "no_options",
                format!("{path} has no `{program}:` in its frontmatter"),
            ));
        }
    };
    build(v.root(), path, program, opts, &fm, &s, extra)
}

/// Run `program` (one that needs no options, such as `quarto`) on the whole Quarto project the
/// note at `path` is in: its own arguments only (`quarto render`), in the folder holding
/// `_quarto.yml`. Approvals are kept for that `_quarto.yml`.
pub fn plan_project(v: &Vault, path: &str, program: &str) -> Result<Invocation, Problem> {
    let s = settings(&v.config());
    s.check(program)?;
    if program != "quarto" || !s.every_note(program) {
        return Err(invalid(format!("{program} does not render projects")));
    }
    let root = crate::links::project_root(&v.index(), path)
        .map(str::to_string)
        .ok_or_else(|| {
            Problem::new(
                "no_project",
                format!("{path} is not in a Quarto project: no _quarto.yml in its folder or above"),
            )
        })?;
    let own = s.programs.get(program).cloned().unwrap_or_default();
    let fm = Mapping::new();
    let yml = if root.is_empty() {
        "_quarto.yml".to_string()
    } else {
        format!("{root}/_quarto.yml")
    };
    let vars = Vars {
        path: &yml,
        root: v.root(),
        frontmatter: &fm,
        today: Vault::today().format("%Y-%m-%d").to_string(),
    };
    let (command, args) = command_of(program, &own, &vars)?;
    let cwd = v.root().join(&root);
    Ok(Invocation {
        note: yml.clone(),
        program: program.to_string(),
        line: line_of(&command, &args),
        hash: hash_of(program, &command, &cwd, &args),
        scope: yml,
        command,
        args,
        cwd,
        output: None,
        timeout: own.timeout.unwrap_or(DEFAULT_TIMEOUT),
    })
}

/// Run `program` (one that runs at the vault's root and is approved once for every note, as
/// the linter is) on the Markdown notes in `folder` ("" for the whole vault), for a terminal:
/// its own arguments, then the folder (`folder/**/*.md` for a program that takes globs, `.` for
/// the vault). Its approval is the one for every note.
pub fn plan_folder(v: &Vault, program: &str, folder: &str) -> Result<Invocation, Problem> {
    let s = settings(&v.config());
    s.check(program)?;
    let own = s.programs.get(program).cloned().unwrap_or_default();
    if !(own.every_note && own.at_root && own.ask_once) {
        return Err(invalid(format!("{program} runs on one note at a time")));
    }
    let folder = folder.trim_matches('/');
    if folder.split('/').any(|p| p == ".." || p == ".") || Path::new(folder).is_absolute() {
        return Err(invalid(format!("{folder} is not a folder in the vault")));
    }
    let fm = Mapping::new();
    let vars = Vars {
        path: folder,
        root: v.root(),
        frontmatter: &fm,
        today: Vault::today().format("%Y-%m-%d").to_string(),
    };
    let (command, mut args) = command_of(program, &own, &vars)?;
    let cwd = v.root().to_path_buf();
    let hash = hash_of(program, &command, &cwd, &args);
    args.push(match (own.globs, folder) {
        (true, "") => "**/*.md".to_string(),
        (true, f) => format!("{}/**/*.md", glob_escape(f)),
        (false, "") => ".".to_string(),
        (false, f) if f.starts_with('-') => format!("./{f}"),
        (false, f) => f.to_string(),
    });
    Ok(Invocation {
        note: folder.to_string(),
        program: program.to_string(),
        line: line_of(&command, &args),
        hash,
        scope: String::new(),
        command,
        args,
        cwd,
        output: None,
        timeout: own.timeout.unwrap_or(DEFAULT_TIMEOUT),
    })
}

/// A folder's name in a glob, its glob characters taken literally.
fn glob_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\*?[]{}()!+@".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// A program a note can be sent to.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Entry {
    pub program: String,
    /// How it is offered (its table's `title`), such as "Render with Quarto".
    pub title: Option<String>,
    /// The note names it in its frontmatter; otherwise it is offered for every note.
    pub from_note: bool,
    pub line: Option<String>,
    pub cwd: Option<String>,
    pub output: Option<String>,
    /// This device has approved this command line.
    pub approved: bool,
    /// Why it cannot run as written (an unknown variable, options that are not a mapping…).
    pub error: Option<String>,
}

/// A key that names a program notes may not be sent to.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Refused {
    pub program: String,
    pub reason: String,
}

#[derive(Serialize, Debug, Clone, PartialEq, Default)]
pub struct Listing {
    pub programs: Vec<Entry>,
    pub refused: Vec<Refused>,
}

/// The programs a note can be sent to: the ones it has options for, in the order written, then
/// those offered for every note (`every_note`) that are installed and that the note does not
/// name, each with its command line; and keys that would name a program on `PATH` but are not
/// allowed.
pub fn programs(v: &Vault, path: &str) -> Result<Listing, Problem> {
    let s = settings(&v.config());
    if !s.enabled {
        return Err(Problem::new(
            "off",
            "The Send to plugin is off in this vault (Settings → Plugins)",
        ));
    }
    let fm = frontmatter(v, path)?;
    let approvals = load(v);
    let mut out = Listing::default();
    for (k, val) in &fm {
        let Some(name) = untag(k).as_str() else {
            continue;
        };
        if !valid_name(name) {
            continue;
        }
        let val = untag(val);
        let candidate = if s.listed(name) {
            !matches!(val, Y::Bool(false))
        } else {
            matches!(val, Y::Mapping(_)) && on_path(name).is_some()
        };
        if !candidate {
            continue;
        }
        if !s.allows(name) {
            out.refused.push(Refused {
                program: name.to_string(),
                reason: not_allowed(name),
            });
            continue;
        }
        out.programs.push(entry(
            &approvals,
            name,
            true,
            &s,
            build(v.root(), path, name, val, &fm, &s, &[]),
        ));
    }
    // Then those for every note, unless the note names them (`quarto: false` leaves Quarto
    // out), when they can be started.
    let none = Y::Null;
    for (name, _) in s.programs.iter().filter(|(_, p)| p.every_note && !p.hidden) {
        if fm.keys().any(|k| untag(k).as_str() == Some(name.as_str())) || !s.allows(name) {
            continue;
        }
        let planned = build(v.root(), path, name, &none, &fm, &s, &[]);
        match &planned {
            Ok(inv) if !found(&inv.command) => continue,
            Err(e) if e.code == "no_command" => continue,
            _ => {}
        }
        out.programs
            .push(entry(&approvals, name, false, &s, planned));
    }
    Ok(out)
}

fn entry(
    approvals: &[Approval],
    name: &str,
    from_note: bool,
    s: &Settings,
    planned: Result<Invocation, Problem>,
) -> Entry {
    let title = s.programs.get(name).and_then(|p| p.title.clone());
    match planned {
        Ok(inv) => Entry {
            program: name.to_string(),
            title,
            from_note,
            approved: approvals
                .iter()
                .any(|a| a.path == inv.scope && a.program == inv.program && a.hash == inv.hash),
            line: Some(inv.line),
            cwd: Some(inv.cwd.to_string_lossy().into_owned()),
            output: inv.output.map(|o| o.to_string_lossy().into_owned()),
            error: None,
        },
        Err(e) => Entry {
            program: name.to_string(),
            title,
            from_note,
            line: None,
            cwd: None,
            output: None,
            approved: false,
            error: Some(e.message),
        },
    }
}

/// Whether a command can be started: a path to an executable file, or a name on `PATH`.
fn found(command: &str) -> bool {
    if command.contains('/') || (cfg!(windows) && command.contains('\\')) {
        executable(Path::new(command))
    } else {
        on_path(command).is_some()
    }
}

/// Where `name` is on `PATH`, as an executable file.
pub fn on_path(name: &str) -> Option<PathBuf> {
    if !valid_name(name) {
        return None;
    }
    let path = std::env::var_os("PATH")?;
    let names: Vec<String> = if cfg!(windows) {
        ["", ".exe", ".cmd", ".bat"]
            .iter()
            .map(|e| format!("{name}{e}"))
            .collect()
    } else {
        vec![name.to_string()]
    };
    std::env::split_paths(&path)
        .find_map(|dir| names.iter().map(|n| dir.join(n)).find(|p| executable(p)))
}

fn executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

// ---------------------------------------------------------------------------------------------
// Approvals

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Approval {
    path: String,
    program: String,
    hash: String,
    /// Seconds since 1970.
    time: i64,
}

#[derive(Serialize, Deserialize, Default)]
struct Record {
    approved: Vec<Approval>,
}

fn file(v: &Vault) -> PathBuf {
    match v.device_dir() {
        Some(d) => d.join("sendto.json"),
        None => v.root().join(FILE),
    }
}

fn load(v: &Vault) -> Vec<Approval> {
    std::fs::read_to_string(file(v))
        .ok()
        .and_then(|t| serde_json::from_str::<Record>(&t).ok())
        .map(|r| r.approved)
        .unwrap_or_default()
}

/// Whether this device has approved this command line.
pub fn is_approved(v: &Vault, inv: &Invocation) -> bool {
    let _l = LOCK.lock();
    load(v)
        .iter()
        .any(|a| a.path == inv.scope && a.program == inv.program && a.hash == inv.hash)
}

/// Approve this command line on this device (in place of the note's earlier one for the
/// program, or the earlier one for every note).
pub fn approve(v: &Vault, inv: &Invocation) {
    let _l = LOCK.lock();
    let mut list = load(v);
    list.retain(|a| !(a.path == inv.scope && a.program == inv.program));
    list.push(Approval {
        path: inv.scope.clone(),
        program: inv.program.clone(),
        hash: inv.hash.clone(),
        time: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    });
    if list.len() > KEEP {
        list.sort_by_key(|a| std::cmp::Reverse(a.time));
        list.truncate(KEEP);
    }
    let path = file(v);
    let Ok(text) = serde_json::to_string_pretty(&Record { approved: list }) else {
        return;
    };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if std::fs::write(&tmp, text + "\n").is_ok() && std::fs::rename(&tmp, &path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

// ---------------------------------------------------------------------------------------------
// Running

/// How a run went.
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct Outcome {
    pub program: String,
    pub line: String,
    /// It exited with status 0.
    pub ok: bool,
    /// Its exit status (None: ended by a signal).
    pub code: Option<i32>,
    /// The end of what it printed.
    pub stdout: String,
    pub stderr: String,
    /// The output file named in its options.
    pub output: Option<String>,
    /// The output file is there after the run.
    pub wrote: bool,
}

/// The message for a program that could not be started.
pub fn spawn_problem(inv: &Invocation, e: &std::io::Error) -> Problem {
    let hint = setting_hint(&inv.program);
    match e.kind() {
        std::io::ErrorKind::NotFound => Problem::new(
            "not_installed",
            format!("{} is not installed or not on PATH ({hint})", inv.command),
        ),
        _ => Problem::new("failed", format!("Could not run {}: {e}", inv.command)),
    }
}

/// Run it in the note's folder, without a terminal, for at most its time limit; the program
/// and everything it started are stopped after that.
#[cfg(feature = "desktop")]
pub fn run(inv: &Invocation) -> Result<Outcome, Problem> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    fn tail(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut keep = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                match r.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        keep.extend_from_slice(&buf[..n]);
                        if keep.len() > 2 * TAIL {
                            keep.drain(..keep.len() - TAIL);
                        }
                    }
                }
            }
            if keep.len() > TAIL {
                keep.drain(..keep.len() - TAIL);
            }
            String::from_utf8_lossy(&keep).trim_end().to_string()
        })
    }

    let mut cmd = Command::new(&inv.command);
    cmd.args(&inv.args)
        .current_dir(&inv.cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // A group of its own, so a time limit stops what it started too (pdflatex…).
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| spawn_problem(inv, &e))?;
    let out = tail(child.stdout.take().expect("piped"));
    let err = tail(child.stderr.take().expect("piped"));
    let started = Instant::now();
    let limit = Duration::from_secs(inv.timeout.max(1));
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if started.elapsed() > limit => {
                #[cfg(unix)]
                // SAFETY: kill(2) on the group the child leads; no memory is involved.
                unsafe {
                    libc::kill(-(child.id() as i32), libc::SIGKILL);
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(Problem::new(
                    "timeout",
                    format!(
                        "{} took longer than {} s and was stopped",
                        inv.program, inv.timeout
                    ),
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(Problem::new("failed", e.to_string())),
        }
    };
    let output = inv.output.as_ref();
    Ok(Outcome {
        program: inv.program.clone(),
        line: inv.line.clone(),
        ok: status.success(),
        code: status.code(),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
        output: output.map(|o| o.to_string_lossy().into_owned()),
        wrote: output.is_some_and(|o| o.exists()),
    })
}

#[cfg(not(feature = "desktop"))]
pub fn run(_inv: &Invocation) -> Result<Outcome, Problem> {
    Err(Problem::new(
        "unsupported",
        "Other programs cannot be run on this platform",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn vars_for<'a>(path: &'a str, root: &'a Path, fm: &'a Mapping) -> Vars<'a> {
        Vars {
            path,
            root,
            frontmatter: fm,
            today: "2026-12-08".into(),
        }
    }

    fn yaml(s: &str) -> Mapping {
        match serde_yaml_ng::from_str::<Y>(s).unwrap() {
            Y::Mapping(m) => m,
            _ => panic!("not a mapping"),
        }
    }

    fn args_of(fm: &str, program: &str) -> Result<(Vec<String>, Option<String>), Problem> {
        let fm = yaml(fm);
        let root = Path::new("/vault");
        let vars = vars_for("Talks/Talk.md", root, &fm);
        arguments(program, fm.get(program).unwrap(), &vars)
    }

    const EXAMPLE: &str = "title: My talk\npandoc:\n  to: revealjs\n  standalone: true\n  V:\n    theme: white\n    progress: true\n  output: \"${this.stem}.html\"\n  css: presentation-theme.css\n  template: presentation-template.html\n";

    #[test]
    fn the_example_from_the_proposal() {
        let (args, output) = args_of(EXAMPLE, "pandoc").unwrap();
        assert_eq!(
            args.join(" "),
            "--to revealjs --standalone -V theme=white -V progress=true --output Talk.html --css presentation-theme.css --template presentation-template.html"
        );
        assert_eq!(output.as_deref(), Some("Talk.html"));
    }

    #[test]
    fn values_of_every_kind() {
        let fm = "p:\n  css: [a.css, b.css]\n  M: {lang: en, draft: null, tags: [x, y]}\n  toc: false\n  number-sections: null\n  slide-level: 2\n  o: out.pdf\n  \"--pdf-engine=xelatex\": true\n  -f: markdown\n  flags: [true, false, null]\n";
        let (args, output) = args_of(fm, "p").unwrap();
        assert_eq!(
            args,
            [
                "--css",
                "a.css",
                "--css",
                "b.css",
                "-M",
                "lang=en",
                "-M",
                "draft",
                "-M",
                "tags=x",
                "-M",
                "tags=y",
                "--slide-level",
                "2",
                "-o",
                "out.pdf",
                "--pdf-engine=xelatex",
                "-f",
                "markdown",
                "--flags"
            ]
        );
        assert_eq!(output.as_deref(), Some("out.pdf"));
        // No options at all.
        for fm in ["p: true\n", "p:\n", "p: {}\n"] {
            assert_eq!(args_of(fm, "p").unwrap(), (vec![], None), "{fm}");
        }
    }

    #[test]
    fn what_cannot_be_options() {
        let e = args_of("p: html\n", "p").unwrap_err();
        assert!(e.message.contains("should hold its options"), "{e}");
        let e = args_of("p:\n  V:\n    a: {b: c}\n", "p").unwrap_err();
        assert!(e.message.starts_with("p.V.a: options nest"), "{e}");
        let e = args_of("p:\n  css: [[a]]\n", "p").unwrap_err();
        assert!(e.message.starts_with("p.css[0]:"), "{e}");
        let e = args_of("p:\n  \"--\": x\n", "p").unwrap_err();
        assert!(e.message.contains("without a name"), "{e}");
    }

    #[test]
    fn variables() {
        let fm = yaml("title: My talk\nyear: 2026\n");
        let root = Path::new("/vault");
        let v = vars_for("Talks/Talk.v2.md", root, &fm);
        let i = |s: &str| interpolate(s, &v, "p.x");
        assert_eq!(
            i("${this.stem}|${this.name}|${this.ext}|${this.path}|${this.folder}|${vault}|${today}").unwrap(),
            "Talk.v2|Talk.v2.md|md|Talks/Talk.v2.md|Talks|/vault|2026-12-08"
        );
        assert_eq!(
            i("${this.title} (${ this.year })").unwrap(),
            "My talk (2026)"
        );
        assert_eq!(
            i("$${this.stem} costs $5").unwrap(),
            "${this.stem} costs $5"
        );
        let e = i("${this.nope}").unwrap_err();
        assert!(
            e.message
                .starts_with("p.x: no variable ${this.nope} (there are this.stem"),
            "{e}"
        );
        assert!(
            i("${this.stem")
                .unwrap_err()
                .message
                .contains("without its closing")
        );
        let home = home().unwrap();
        assert_eq!(
            i("~/exports/${this.stem}.html").unwrap(),
            home.join("exports/Talk.v2.html").to_string_lossy()
        );
        assert_eq!(i("a~/b").unwrap(), "a~/b");
        // At the vault's root.
        let v = vars_for("Talk.md", root, &fm);
        assert_eq!(interpolate("[${this.folder}]", &v, "x").unwrap(), "[]");
    }

    #[test]
    fn quoting() {
        assert_eq!(quote("--to"), "--to");
        assert_eq!(quote("theme=white"), "theme=white");
        assert_eq!(quote("My Talk.md"), "'My Talk.md'");
        assert_eq!(quote("it's"), "'it'\\''s'");
        assert_eq!(quote(""), "''");
    }

    fn cfg(toml: &str) -> Config {
        toml::from_str(toml).unwrap()
    }

    #[test]
    fn which_programs_may_run() {
        let s = settings(&cfg(""));
        // Quarto and the linter too, while their plugins are on.
        assert!(s.enabled && !s.allow_all && s.allowed == ["pandoc", "quarto", "lint", "lint-fix"]);
        let s = settings(&cfg(
            "[plugins.quarto]\nenabled = false\n[plugins.lint]\nenabled = false\n",
        ));
        assert!(s.allowed == ["pandoc"] && !s.every_note("quarto") && !s.every_note("lint"));
        assert!(s.check("pandoc").is_ok());
        assert_eq!(s.check("marp").unwrap_err().code, "not_allowed");
        let s = settings(&cfg(
            "[plugins.sendto]\nallowed = \"pandoc\\nmarp, typst\\n\"\n[plugins.sendto.programs.quarto]\ncommand = \"/opt/quarto\"\nargs = [\"render\"]\ntimeout = 600\n",
        ));
        assert_eq!(
            s.allowed,
            ["pandoc", "marp", "typst", "quarto", "lint", "lint-fix"]
        );
        assert!(s.check("quarto").is_ok() && s.check("typst").is_ok());
        assert_eq!(
            s.programs["quarto"],
            ProgramSettings {
                command: Some("/opt/quarto".into()),
                args: vec!["render".into()],
                timeout: Some(600),
                every_note: true,
                title: Some("Render with Quarto".into()),
                file_first: true,
                ..Default::default()
            }
        );
        let s = settings(&cfg("[plugins.sendto]\nallowed = \"\"\n"));
        assert_eq!(s.check("pandoc").unwrap_err().code, "not_allowed");
        let s = settings(&cfg("[plugins.sendto]\nallowed = \"\"\nallow_all = true\n"));
        assert!(s.check("anything").is_ok());
        assert_eq!(s.check("../bin/sh").unwrap_err().code, "invalid");
        assert_eq!(s.check("/bin/sh").unwrap_err().code, "invalid");
        assert_eq!(s.check("-rf").unwrap_err().code, "invalid");
        let s = settings(&cfg("[plugins.sendto]\nenabled = false\n"));
        assert_eq!(s.check("pandoc").unwrap_err().code, "off");
    }

    #[test]
    fn the_settings_page_keeps_program_tables() {
        let current = "[plugins.sendto]\nallowed = \"pandoc\"\n\n[plugins.sendto.programs.quarto]\nargs = [\"render\"] # Quarto's\n";
        let mut values = serde_json::Map::new();
        values.insert("plugins.sendto.allow_all".into(), J::Bool(true));
        values.insert(
            "plugins.sendto.allowed".into(),
            J::String("pandoc\nquarto".into()),
        );
        let text =
            crate::config::with_values(Path::new("/nonexistent"), Some(current), &values).unwrap();
        assert!(
            text.contains("[plugins.sendto.programs.quarto]\nargs = [\"render\"] # Quarto's"),
            "{text}"
        );
        let s = settings(&cfg(&text));
        assert!(
            s.allow_all
                && s.allowed == ["pandoc", "quarto", "lint", "lint-fix"]
                && s.programs["quarto"].args == ["render"]
        );
    }

    fn vault(config: &str, notes: &[(&str, &str)]) -> (tempfile::TempDir, Arc<Vault>) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join(".ox")).unwrap();
        std::fs::write(dir.path().join(".ox/config.toml"), config).unwrap();
        for (p, t) in notes {
            let full = dir.path().join(p);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, t).unwrap();
        }
        let v = Vault::open(dir.path()).unwrap();
        (dir, v)
    }

    const FAKE: &str = "[plugins.sendto]\nallowed = \"pandoc\"\n[plugins.sendto.programs.fake]\ncommand = \"sh\"\nargs = [\"-c\", \"printf '%s\\\\n' \\\"$@\\\" > args.txt; echo done; echo careful >&2\", \"sh\"]\n[plugins.sendto.programs.failing]\ncommand = \"sh\"\nargs = [\"-c\", \"echo 'no such format' >&2; exit 3\", \"sh\"]\n[plugins.sendto.programs.slow]\ncommand = \"sh\"\nargs = [\"-c\", \"sleep 30\", \"sh\"]\ntimeout = 1\n[plugins.sendto.programs.missing]\ncommand = \"ox-no-such-program\"\n[plugins.quarto]\ncommand = \"/nonexistent/quarto\"\n[plugins.lint]\ncommand = \"/nonexistent/linter\"\n";

    #[test]
    fn a_plan_runs_in_the_notes_folder() {
        let note = format!("---\n{EXAMPLE}---\n# Talk\n");
        let (d, v) = vault(FAKE, &[("Talks/My Talk.md", &note)]);
        let inv = plan(&v, "Talks/My Talk.md", "pandoc", &[]).unwrap();
        assert_eq!(inv.command, "pandoc");
        assert_eq!(inv.cwd, d.path().canonicalize().unwrap().join("Talks"));
        assert_eq!(inv.args.last().unwrap(), "My Talk.md");
        assert_eq!(inv.output, Some(inv.cwd.join("My Talk.html")));
        assert_eq!(
            inv.line,
            "pandoc --to revealjs --standalone -V theme=white -V progress=true --output 'My Talk.html' --css presentation-theme.css --template presentation-template.html 'My Talk.md'"
        );
        assert_eq!(inv.timeout, DEFAULT_TIMEOUT);
        let with = plan(
            &v,
            "Talks/My Talk.md",
            "pandoc",
            &["--slide-level=2".into()],
        )
        .unwrap();
        assert_eq!(
            with.args[with.args.len() - 2..],
            ["--slide-level=2", "My Talk.md"]
        );
        assert_ne!(with.hash, inv.hash);

        // The body changes nothing; the options do.
        std::fs::write(
            d.path().join("Talks/My Talk.md"),
            format!("{note}\nMore.\n"),
        )
        .unwrap();
        assert_eq!(
            plan(&v, "Talks/My Talk.md", "pandoc", &[]).unwrap().hash,
            inv.hash
        );
        std::fs::write(
            d.path().join("Talks/My Talk.md"),
            note.replace("white", "black"),
        )
        .unwrap();
        assert_ne!(
            plan(&v, "Talks/My Talk.md", "pandoc", &[]).unwrap().hash,
            inv.hash
        );

        assert_eq!(
            plan(&v, "Talks/My Talk.md", "fake", &[]).unwrap_err().code,
            "no_options"
        );
        assert_eq!(
            plan(&v, "Talks/My Talk.md", "marp", &[]).unwrap_err().code,
            "not_allowed"
        );
        assert_eq!(
            plan(&v, "Talks/Nope.md", "pandoc", &[]).unwrap_err().code,
            "not_found"
        );
    }

    #[test]
    fn a_programs_own_command_and_arguments() {
        let (_d, v) = vault(
            "[plugins.sendto.programs.quarto]\ncommand = \"~/bin/quarto\"\nargs = [\"render\"]\n",
            &[("Q.md", "---\nquarto: {to: revealjs}\n---\n")],
        );
        let inv = plan(&v, "Q.md", "quarto", &[]).unwrap();
        assert_eq!(
            inv.command,
            home().unwrap().join("bin/quarto").to_string_lossy()
        );
        // Quarto's file goes first, before the note's options.
        assert_eq!(inv.args, ["render", "Q.md", "--to", "revealjs"]);
        // Any program can ask for that (`file_first`); others get the file last.
        let (_d, v) = vault(
            "[plugins.sendto.programs.conv]\nargs = [\"run\"]\nfile_first = true\n[plugins.sendto.programs.pandoc]\n",
            &[("C.md", "---\nconv: {to: x}\npandoc: {to: x}\n---\n")],
        );
        assert_eq!(
            plan(&v, "C.md", "conv", &[]).unwrap().args,
            ["run", "C.md", "--to", "x"]
        );
        assert_eq!(
            plan(&v, "C.md", "pandoc", &[]).unwrap().args,
            ["--to", "x", "C.md"]
        );
    }

    #[test]
    fn quarto_renders_without_options_and_whole_projects() {
        let cfg = "[plugins.quarto]\ncommand = \"/opt/quarto/bin/quarto\"\n";
        let (d, v) = vault(
            cfg,
            &[
                ("Site/_quarto.yml", "project:\n  type: website\n"),
                ("Site/Posts/Talk.qmd", "---\ntitle: Talk\n---\n# Talk\n"),
                (
                    "Site/Posts/Paper.md",
                    "---\nquarto: {to: pdf}\n---\n# Paper\n",
                ),
                ("Loose.qmd", "# Loose\n"),
            ],
        );
        let inv = plan(&v, "Site/Posts/Talk.qmd", "quarto", &[]).unwrap();
        assert_eq!(inv.line, "/opt/quarto/bin/quarto render Talk.qmd");
        assert_eq!(inv.cwd, d.path().join("Site/Posts"));
        let inv = plan(&v, "Site/Posts/Paper.md", "quarto", &[]).unwrap();
        // Quarto takes the file first: with `--to pdf` before it, it renders nothing.
        assert_eq!(inv.line, "/opt/quarto/bin/quarto render Paper.md --to pdf");
        let inv = plan_project(&v, "Site/Posts/Talk.qmd", "quarto").unwrap();
        assert_eq!(inv.line, "/opt/quarto/bin/quarto render");
        assert_eq!(inv.cwd, d.path().join("Site"));
        assert_eq!(inv.note, "Site/_quarto.yml");
        assert_eq!(
            plan_project(&v, "Loose.qmd", "quarto").unwrap_err().code,
            "no_project"
        );
        assert_eq!(
            plan_project(&v, "Loose.qmd", "pandoc").unwrap_err().code,
            "invalid"
        );
        // Pandoc still needs its options.
        assert_eq!(
            plan(&v, "Loose.qmd", "pandoc", &[]).unwrap_err().code,
            "no_options"
        );
        // Off with its plugin.
        let (_d, v) = vault(
            "[plugins.quarto]\nenabled = false\n",
            &[("Loose.qmd", "# Loose\n")],
        );
        assert_eq!(
            plan(&v, "Loose.qmd", "quarto", &[]).unwrap_err().code,
            "not_allowed"
        );
    }

    #[test]
    fn quarto_notes_can_be_sent() {
        let (_d, v) = vault(
            FAKE,
            &[("Talks/Talk.qmd", "---\nfake: {to: html}\n---\n# Talk\n")],
        );
        let l = programs(&v, "Talks/Talk.qmd").unwrap();
        assert_eq!(l.programs.len(), 1);
        let line = l.programs[0].line.as_deref().unwrap();
        assert!(line.ends_with("--to html Talk.qmd"), "{line}");
    }

    #[test]
    fn listing_a_notes_programs() {
        let (_d, v) = vault(
            FAKE,
            &[(
                "N.md",
                "---\ntitle: N\nfake: {to: x}\nsh: {c: true}\nauthor: {name: Me}\npandoc: {output: \"${this.nope}\"}\n---\n",
            )],
        );
        let l = programs(&v, "N.md").unwrap();
        assert_eq!(
            l.programs
                .iter()
                .map(|e| e.program.as_str())
                .collect::<Vec<_>>(),
            ["fake", "pandoc"]
        );
        assert_eq!(
            l.programs[0].line.as_deref(),
            Some(
                "sh -c 'printf '\\''%s\\n'\\'' \"$@\" > args.txt; echo done; echo careful >&2' sh --to x N.md"
            )
        );
        assert!(!l.programs[0].approved && l.programs[0].error.is_none());
        assert!(
            l.programs[1]
                .error
                .as_deref()
                .unwrap()
                .contains("${this.nope}")
        );
        // `sh` is a program on PATH, but not one notes may be sent to; `author` is no program.
        assert_eq!(l.refused.len(), 1);
        assert_eq!(l.refused[0].program, "sh");

        let inv = plan(&v, "N.md", "fake", &[]).unwrap();
        assert!(!is_approved(&v, &inv));
        approve(&v, &inv);
        assert!(is_approved(&v, &inv));
        assert!(programs(&v, "N.md").unwrap().programs[0].approved);
        assert!(v.root().join(FILE).exists());
        assert!(
            crate::git::machine_file(FILE) && crate::git::machine_file("Shared/.ox/sendto.json")
        );

        let (_d, v) = vault(
            "[plugins.sendto]\nallow_all = true\n",
            &[("N.md", "---\nsh: {c: true}\nauthor: {name: Me}\n---\n")],
        );
        let l = programs(&v, "N.md").unwrap();
        // Programs for every note (a linter, Quarto) are listed too, where they are installed.
        let own: Vec<_> = l.programs.iter().filter(|p| p.from_note).collect();
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].program, "sh");
        assert!(l.refused.is_empty());

        let (_d, v) = vault("[plugins.sendto]\nenabled = false\n", &[("N.md", "x")]);
        assert_eq!(programs(&v, "N.md").unwrap_err().code, "off");
    }

    #[cfg(unix)]
    #[test]
    fn programs_for_every_note() {
        // A stand-in Quarto that can be started, a program of the vault's own for every note,
        // and one that is not installed.
        let bin = tempfile::tempdir().unwrap();
        let quarto = bin.path().join("quarto");
        std::fs::write(&quarto, "#!/bin/sh\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&quarto, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let cfg = format!(
            "[plugins.quarto]\ncommand = \"{}\"\n[plugins.sendto.programs.words]\ncommand = \"sh\"\nargs = [\"-c\", \"wc -w \\\"$1\\\"\", \"sh\"]\nevery_note = true\ntitle = \"Count the words\"\n[plugins.sendto.programs.gone]\ncommand = \"ox-no-such-program\"\nevery_note = true\n[plugins.lint]\ncommand = \"/nonexistent/linter\"\n",
            quarto.display()
        );
        let (_d, v) = vault(
            &cfg,
            &[
                ("Talk.md", "---\npandoc: {to: html}\n---\n# Talk\n"),
                ("Plain.md", "# Plain\n"),
                ("Not here.md", "---\nquarto: false\n---\n"),
            ],
        );
        let l = programs(&v, "Talk.md").unwrap();
        let seen: Vec<_> = l
            .programs
            .iter()
            .map(|e| (e.program.as_str(), e.title.as_deref(), e.from_note))
            .collect();
        // The note's own first; then the others by name; the one not installed left out.
        assert_eq!(
            seen,
            [
                ("pandoc", None, true),
                ("quarto", Some("Render with Quarto"), false),
                ("words", Some("Count the words"), false),
            ]
        );
        assert_eq!(
            l.programs[1].line.as_deref(),
            Some(format!("{} render Talk.md", quarto.display()).as_str())
        );
        // A note naming no program still has them; `quarto: false` leaves Quarto out.
        let names = |p: &str| {
            programs(&v, p)
                .unwrap()
                .programs
                .into_iter()
                .map(|e| e.program)
                .collect::<Vec<_>>()
        };
        assert_eq!(names("Plain.md"), ["quarto", "words"]);
        assert_eq!(names("Not here.md"), ["words"]);
        // They run with no key, and are approved for each note, as the others are.
        let inv = plan(&v, "Plain.md", "words", &[]).unwrap();
        assert_eq!(inv.args, ["-c", "wc -w \"$1\"", "sh", "Plain.md"]);
        approve(&v, &inv);
        assert!(programs(&v, "Plain.md").unwrap().programs[1].approved);
        assert!(!programs(&v, "Talk.md").unwrap().programs[2].approved);
        // Without `every_note`, a program's table still needs the note's key.
        let (_d, v) = vault(
            "[plugins.sendto.programs.words]\ncommand = \"sh\"\n[plugins.quarto]\nenabled = false\n[plugins.lint]\nenabled = false\n",
            &[("Plain.md", "# Plain\n")],
        );
        assert!(programs(&v, "Plain.md").unwrap().programs.is_empty());
        assert_eq!(
            plan(&v, "Plain.md", "words", &[]).unwrap_err().code,
            "no_options"
        );
    }

    #[test]
    fn words_as_a_shell_splits_them() {
        assert_eq!(
            split_words(r#"  check --config "my rules.jsonc" it\'s 'a "b"' x\ y "" "#),
            [
                "check",
                "--config",
                "my rules.jsonc",
                "it's",
                "a \"b\"",
                "x y",
                ""
            ]
        );
        assert!(split_words("   ").is_empty());
    }

    #[test]
    fn the_linter_from_the_lint_plugin() {
        // markdownlint-cli2 to start with: its paths are globs, so a note goes literally.
        let s = settings(&cfg(""));
        let lint = &s.programs["lint"];
        assert_eq!(lint.command.as_deref(), Some("markdownlint-cli2"));
        assert!(lint.args.is_empty() && lint.globs && lint.at_root && lint.ask_once);
        assert_eq!(
            (lint.timeout, lint.title.as_deref(), lint.hidden),
            (Some(LINT_TIMEOUT), Some("Lint the note"), false)
        );
        assert_eq!(s.programs["lint-fix"].args, ["--fix"]);
        assert!(s.programs["lint-fix"].hidden && s.every_note("lint-fix"));
        let s = settings(&cfg("[plugins.lint]\npreset = \"rumdl\"\ntimeout = 5\n"));
        assert_eq!(s.programs["lint"].command.as_deref(), Some("rumdl"));
        assert_eq!(
            s.programs["lint"].args,
            ["check", "--color", "never", "--flavor", "quarto"]
        );
        assert_eq!(
            s.programs["lint-fix"].args,
            ["check", "--fix", "--color", "never", "--flavor", "quarto"]
        );
        assert!(!s.programs["lint"].globs && s.programs["lint"].timeout == Some(5));
        // Another linter: its command and arguments as typed.
        let s = settings(&cfg(
            "[plugins.lint]\npreset = \"other\"\ncommand = \"~/bin/mylint\"\nargs = \"--format 'one line'\"\nfix_args = \"--fix\"\n",
        ));
        assert_eq!(s.programs["lint"].command.as_deref(), Some("~/bin/mylint"));
        assert_eq!(s.programs["lint"].args, ["--format", "one line"]);
        assert_eq!(s.programs["lint-fix"].args, ["--fix"]);
        // A table of the vault's own wins, as Quarto's does.
        let s = settings(&cfg(
            "[plugins.sendto.programs.lint]\ncommand = \"vale\"\nevery_note = true\nat_root = true\nask_once = true\n",
        ));
        let lint = &s.programs["lint"];
        assert!(lint.command.as_deref() == Some("vale") && lint.at_root && lint.ask_once);
        assert!(!lint.hidden && !lint.globs && lint.title.is_none());
    }

    #[cfg(unix)]
    #[test]
    fn the_linter_runs_at_the_root_and_is_asked_once() {
        let bin = tempfile::tempdir().unwrap();
        let linter = bin.path().join("mdlint");
        std::fs::write(&linter, "#!/bin/sh\n").unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&linter, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let cfg = |preset: &str, args: &str| {
            format!(
                "[plugins.quarto]\nenabled = false\n[plugins.lint]\npreset = \"{preset}\"\ncommand = \"{}\"\nargs = \"{args}\"\n",
                linter.display()
            )
        };
        let notes = [
            ("Notes/A (draft).md", "# A\n"),
            ("B.md", "# B\n"),
            ("-dash.md", "# Dash\n"),
            ("Own.md", "---\nlint: {config: strict.jsonc}\n---\n"),
            ("Off.md", "---\nlint: false\n---\n"),
        ];
        let (d, v) = vault(&cfg("markdownlint-cli2", ""), &notes);
        let root = d.path().canonicalize().unwrap();
        // At the vault's root, with the note's vault path, taken literally.
        let inv = plan(&v, "Notes/A (draft).md", "lint", &[]).unwrap();
        assert_eq!(
            (inv.cwd.as_path(), inv.args.as_slice()),
            (root.as_path(), &[":Notes/A (draft).md".to_string()][..])
        );
        assert_eq!(
            inv.line,
            format!("{} ':Notes/A (draft).md'", linter.display())
        );
        assert_eq!(inv.scope, "");
        // Offered for every note; the fix is not, but runs by name.
        let names = |p: &str| {
            programs(&v, p)
                .unwrap()
                .programs
                .into_iter()
                .map(|e| (e.program, e.approved))
                .collect::<Vec<_>>()
        };
        assert_eq!(names("B.md"), [("lint".to_string(), false)]);
        assert!(names("Off.md").is_empty());
        assert_eq!(
            plan(&v, "B.md", "lint-fix", &[]).unwrap().args,
            ["--fix", ":B.md"]
        );
        // Approved on one note, approved on every note; a note's own options are asked about.
        approve(&v, &inv);
        assert_eq!(names("B.md"), [("lint".to_string(), true)]);
        let own = plan(&v, "Own.md", "lint", &[]).unwrap();
        assert_eq!(own.args, ["--config", "strict.jsonc", ":Own.md"]);
        assert!(own.scope == "Own.md" && !is_approved(&v, &own));
        assert!(!is_approved(
            &v,
            &plan(&v, "B.md", "lint-fix", &[]).unwrap()
        ));
        // On a folder or the vault, for a terminal: as globs, under the same approval.
        let f = plan_folder(&v, "lint", "Projects (old)/").unwrap();
        assert_eq!(f.args, ["Projects \\(old\\)/**/*.md"]);
        assert!(f.cwd == root && is_approved(&v, &f));
        assert_eq!(plan_folder(&v, "lint", "").unwrap().args, ["**/*.md"]);
        assert_eq!(plan_folder(&v, "lint", "../x").unwrap_err().code, "invalid");
        assert_eq!(plan_folder(&v, "pandoc", "").unwrap_err().code, "invalid");
        // Changed arguments are asked about again.
        let (_d2, v2) = vault(&cfg("markdownlint-cli2", "--no-globs"), &notes);
        assert!(!is_approved(&v2, &plan(&v2, "B.md", "lint", &[]).unwrap()));
        // A linter that takes paths: plain, `./` before one starting with a dash.
        let (_d, v) = vault(&cfg("rumdl", ""), &notes);
        assert_eq!(
            plan(&v, "Notes/A (draft).md", "lint", &[]).unwrap().args,
            [
                "check",
                "--color",
                "never",
                "--flavor",
                "quarto",
                "Notes/A (draft).md"
            ]
        );
        assert_eq!(
            plan(&v, "-dash.md", "lint", &[])
                .unwrap()
                .args
                .last()
                .unwrap(),
            "./-dash.md"
        );
        assert_eq!(
            plan_folder(&v, "lint", "Notes")
                .unwrap()
                .args
                .last()
                .unwrap(),
            "Notes"
        );
        assert_eq!(
            plan_folder(&v, "lint", "").unwrap().args.last().unwrap(),
            "."
        );
        // Another linter with no command yet: not offered, and says where to set it.
        let (_d, v) = vault(
            "[plugins.quarto]\nenabled = false\n[plugins.lint]\npreset = \"other\"\n",
            &notes,
        );
        assert!(programs(&v, "B.md").unwrap().programs.is_empty());
        let e = plan(&v, "B.md", "lint", &[]).unwrap_err();
        assert!(
            e.code == "no_command" && e.message.contains("Plugin options → Lint"),
            "{e}"
        );
    }

    #[cfg(all(unix, feature = "desktop"))]
    #[test]
    fn running_programs() {
        let (d, v) = vault(
            FAKE,
            &[(
                "Talks/Talk.md",
                "---\nfake:\n  to: revealjs\n  V: {theme: white}\n  output: \"${this.stem}.txt\"\nfailing: true\nslow: true\nmissing: true\n---\n",
            )],
        );
        let inv = plan(&v, "Talks/Talk.md", "fake", &[]).unwrap();
        let o = run(&inv).unwrap();
        assert!(o.ok && o.code == Some(0), "{o:?}");
        assert_eq!(o.stdout, "done");
        assert_eq!(o.stderr, "careful");
        assert!(!o.wrote);
        assert_eq!(
            std::fs::read_to_string(d.path().join("Talks/args.txt")).unwrap(),
            "--to\nrevealjs\n-V\ntheme=white\n--output\nTalk.txt\nTalk.md\n"
        );

        let o = run(&plan(&v, "Talks/Talk.md", "failing", &[]).unwrap()).unwrap();
        assert!(
            !o.ok && o.code == Some(3) && o.stderr == "no such format",
            "{o:?}"
        );

        let started = std::time::Instant::now();
        let e = run(&plan(&v, "Talks/Talk.md", "slow", &[]).unwrap()).unwrap_err();
        assert_eq!(e.code, "timeout");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));

        let e = run(&plan(&v, "Talks/Talk.md", "missing", &[]).unwrap()).unwrap_err();
        assert_eq!(e.code, "not_installed");
        assert!(
            e.message.contains("[plugins.sendto.programs.missing]"),
            "{e}"
        );
    }

    #[cfg(all(unix, feature = "desktop"))]
    #[test]
    fn through_the_rpc() {
        use serde_json::json;
        let (d, v) = vault(FAKE, &[("Talks/Talk.md", "---\nfake: {to: html}\n---\n")]);
        let call = |m: &str, p: J| crate::rpc::dispatch(&v, m, p);
        let l = call("sendto.programs", json!({ "path": "Talks/Talk.md" })).unwrap();
        assert_eq!(l["programs"][0]["program"], "fake");
        assert_eq!(l["programs"][0]["approved"], false);
        let e = call(
            "sendto.run",
            json!({ "path": "Talks/Talk.md", "program": "fake" }),
        )
        .unwrap_err();
        assert_eq!(e.code, "not_approved");
        assert!(
            e.data.unwrap()["line"]
                .as_str()
                .unwrap()
                .ends_with("sh --to html Talk.md")
        );
        assert!(!d.path().join("Talks/args.txt").exists());
        let o = call(
            "sendto.run",
            json!({ "path": "Talks/Talk.md", "program": "fake", "approve": true }),
        )
        .unwrap();
        assert_eq!(o["ok"], true);
        assert!(d.path().join("Talks/args.txt").exists());
        // Approved now: no need to say so again.
        let o = call(
            "sendto.run",
            json!({ "path": "Talks/Talk.md", "program": "fake" }),
        )
        .unwrap();
        assert_eq!(o["stdout"], "done");
        let e = call(
            "sendto.run",
            json!({ "path": "Talks/Talk.md", "program": "marp" }),
        )
        .unwrap_err();
        assert_eq!(e.code, "not_allowed");
        assert_eq!(crate::rpc::features()["send_to"], true);
        // The linter on a folder, for a terminal: asked about once, as for every note.
        let folder = json!({ "program": "lint", "folder": "Talks" });
        let e = call("sendto.plan_folder", folder.clone()).unwrap_err();
        let data = e.data.unwrap();
        assert!(e.code == "not_approved" && data["once"] == true);
        assert_eq!(data["line"], "/nonexistent/linter 'Talks/**/*.md'");
        let mut approve = folder.clone();
        approve["approve"] = json!(true);
        assert_eq!(
            call("sendto.plan_folder", approve).unwrap()["line"],
            data["line"]
        );
        assert!(call("sendto.plan_folder", folder).is_ok());
        let e = call(
            "sendto.run",
            json!({ "path": "Talks/Talk.md", "program": "lint" }),
        );
        // Approved for the note too (and then not installed, as here).
        assert_eq!(e.unwrap_err().code, "not_installed");
    }

    #[cfg(all(unix, feature = "desktop"))]
    #[test]
    fn agents_ask_in_ox_first() {
        use serde_json::json;
        let (d, v) = vault(
            FAKE,
            &[
                ("Talks/Talk.md", "---\nfake: {to: html}\n---\n"),
                ("Two.md", "---\nfake: true\npandoc: true\n---\n"),
                ("None.md", "---\nsh: {c: true}\n---\n"),
            ],
        );
        let send = |args: J| crate::mcp::call_tool_text_as(&v, "send_to", &args, "Claude");
        // No window to ask in.
        let e = send(json!({ "path": "Talk" })).unwrap_err();
        assert!(
            e.contains("could not be asked")
                && e.contains("Ask the user to send Talks/Talk.md to fake in Ox once"),
            "{e}"
        );
        let e = send(json!({ "path": "Two" })).unwrap_err();
        assert_eq!(e, "Two.md has options for fake, pandoc: say which program");
        let e = send(json!({ "path": "None" })).unwrap_err();
        assert!(e.starts_with("sh is not one of the programs"), "{e}");

        // An editor that answers no, then yes.
        v.ui_window(1);
        let asked = Arc::new(Mutex::new(Vec::<J>::new()));
        let (tx, rx) = std::sync::mpsc::channel::<(u64, String, J)>();
        v.subscribe(move |e| {
            if let crate::vault::Event::UiRequest { id, method, params } = e {
                let _ = tx.send((*id, method.clone(), params.clone()));
            }
        });
        let (v2, asked2) = (v.clone(), asked.clone());
        std::thread::spawn(move || {
            while let Ok((id, method, params)) = rx.recv() {
                assert_eq!(method, "sendto.approve");
                let mut a = asked2.lock();
                a.push(params);
                v2.ui_reply(id, Ok(json!({ "approved": a.len() > 1 })));
            }
        });
        let e = send(json!({ "path": "Talk" })).unwrap_err();
        assert!(e.starts_with("The user did not allow `sh -c"), "{e}");
        assert!(!d.path().join("Talks/args.txt").exists());
        let t = send(json!({ "path": "Talk", "program": "fake" })).unwrap();
        assert!(
            t.starts_with("Ran `sh -c ")
                && t.contains("in the folder of Talks/Talk.md: it succeeded.")
                && t.contains("Output:\ndone")
                && t.contains("Errors and warnings:\ncareful"),
            "{t}"
        );
        // Approved: not asked again.
        send(json!({ "path": "Talk" })).unwrap();
        let a = asked.lock();
        assert_eq!(a.len(), 2);
        assert_eq!(a[0]["agent"], "Claude");
        assert_eq!(a[0]["path"], "Talks/Talk.md");
        assert!(
            a[0]["line"]
                .as_str()
                .unwrap()
                .ends_with("--to html Talk.md")
        );
    }
}
