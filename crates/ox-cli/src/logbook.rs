//! `ox logbook`: the Logbook's commands (OX-159). Each is a `logbook.*` RPC method, called in
//! the running Ox for the vault when there is one, so its writes go through the open editor's
//! save path, and otherwise in a vault opened here. Either way the Logbook's guard checks every
//! write, and the answers are the same.

use anyhow::{Context, Result};
use clap::Subcommand;
use ox_core::ox_logbook::make::parse_value;
use ox_core::ox_logbook::rules::{self, Problem};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

#[derive(Subcommand)]
pub enum LogbookCmd {
    /// Make a folder of the vault a logbook (the vault itself without one), with starter packs
    Init {
        /// The folder, from the vault's root
        folder: Option<String>,
        /// A starter pack of kinds: biologics or ml (more than one with --pack again)
        #[arg(long = "pack")]
        packs: Vec<String>,
    },
    /// Make a record of a kind (`vhh`, `binding_bli@1`), as a draft for an entry
    New {
        kind: String,
        #[command(flatten)]
        f: FieldArgs,
        /// A draft entry that produces it: written to its `produces` too
        #[arg(long)]
        produced_by: Option<String>,
        /// An entry of the same kind to start from: its `params` and `protocol`
        #[arg(long)]
        from: Option<String>,
    },
    /// Make an entity derived from another: the parent's identity, with --set over it
    Derive {
        /// The parent entity's ID
        parent: String,
        /// How it was made from the parent (the kind's `relations`)
        #[arg(long)]
        relation: Option<String>,
        /// Another kind than the parent's
        #[arg(long)]
        kind: Option<String>,
        #[command(flatten)]
        f: FieldArgs,
        #[arg(long)]
        produced_by: Option<String>,
    },
    /// Seal a draft entry: it never changes again, and the logbook's timestamp authority is
    /// asked for its token. Refused while it has errors
    Seal { id: String },
    /// Ask the logbook's timestamp authority for the tokens of sealed entries still waiting
    /// for one (all of them, or these)
    Timestamp { ids: Vec<String> },
    /// Put a file in the blob store and attach it to a draft entry
    Attach {
        id: String,
        file: PathBuf,
        /// The entry's result table: a CSV under its kind's `results_row`
        #[arg(long)]
        table: bool,
        /// The name to give it (default: the file's)
        #[arg(long)]
        name: Option<String>,
    },
    /// Import an instrument's export (CSV, or XLSX, XLS and ODS) as a draft entry with its
    /// result table. Columns are matched to the kind's subjects, measures and result columns
    /// by their names, unless --subject, --measure and --column say otherwise. Nothing is made
    /// while a row has a problem, unless --skip-errors
    Import(Box<ImportArgs>),
    /// Correct a sealed entry with a new draft that supersedes it
    Supersede {
        id: String,
        /// Why (required)
        #[arg(long)]
        reason: String,
        #[command(flatten)]
        f: FieldArgs,
    },
    /// Rewrite records into canonical form (sealed entries never)
    Fmt {
        /// List the records that are not, and change nothing
        #[arg(long)]
        check: bool,
    },
    /// An entity's log: the entries about it and what came from it, newest first
    Log {
        id: String,
        /// Generations of descendants: 0, a number or all (default: the logbook's [log] depth)
        #[arg(long)]
        depth: Option<String>,
        /// Only entries of this kind (again for more)
        #[arg(long = "kind")]
        kinds: Vec<String>,
        /// Drafts too
        #[arg(long)]
        drafts: bool,
    },
    /// An entity's ancestors and descendants
    Lineage {
        id: String,
        #[arg(long)]
        depth: Option<String>,
    },
    /// Entities by measures, as CSV: each cell the latest value from a sealed entry
    Matrix {
        /// Entity kinds (default: all)
        #[arg(long = "kind")]
        kinds: Vec<String>,
        /// Entry kinds whose results count (default: all)
        #[arg(long = "entry-kind")]
        entry_kinds: Vec<String>,
        /// Measures, in the order of the columns (default: every one with a value)
        #[arg(long = "measure")]
        measures: Vec<String>,
        /// Only entities with this tag
        #[arg(long)]
        tag: Option<String>,
    },
    /// The logbook's kinds in prose, for people and agents
    Describe { kind: Option<String> },
    /// Every rule; every blob the records name, in the store and unaltered; every timestamp
    /// token; and the Git history: each commit against its parents, signed, and its signature
    Verify,
    /// The vault's logbooks and their kinds
    List,
    /// Keep the logbook's blob store with Git LFS: its blobs are committed as Git LFS
    /// pointers, and pushed to the remote's LFS store
    Lfs,
    /// Git hooks running the Logbook's gate: `install` puts pre-commit and pre-push in this
    /// folder's repository; `pre-commit`, `pre-push` and `pre-receive` are what they run
    Hook {
        /// install, pre-commit, pre-push or pre-receive
        name: String,
        /// Git's arguments to the hook (for install, the repository's folder)
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
}

/// `ox logbook hook …`, as `ox-gate hook …`: in the current folder's repository, without a
/// vault.
fn hook(name: &str, args: &[String]) -> Result<()> {
    use ox_core::ox_logbook::hooks;
    if name == "install" {
        let dir = args
            .first()
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        for p in hooks::install(&dir, "ox logbook").map_err(anyhow::Error::msg)? {
            println!("wrote {}", p.display());
        }
        return Ok(());
    }
    let mut input = String::new();
    if name != "pre-commit" {
        use std::io::Read;
        std::io::stdin().read_to_string(&mut input)?;
    }
    let problems =
        hooks::run(name, std::path::Path::new("."), args, &input).map_err(anyhow::Error::msg)?;
    let (lines, last) = hooks::report(name, &problems);
    for l in lines {
        eprintln!("{l}");
    }
    if !problems.is_empty() {
        eprintln!("{last}");
    }
    if problems.iter().any(ox_core::ox_logbook::Problem::is_error) {
        std::process::exit(1);
    }
    Ok(())
}

/// `ox logbook import`'s arguments, boxed: they are many.
#[derive(clap::Args)]
pub struct ImportArgs {
    file: PathBuf,
    /// The entry's kind: one with a result table (`binding_bli`)
    #[arg(long)]
    kind: String,
    /// The sheet of a spreadsheet (default: the first with a table)
    #[arg(long)]
    sheet: Option<String>,
    /// The header's row, as the sheet numbers it (default: found)
    #[arg(long)]
    header: Option<usize>,
    /// The column naming each row's subject, by ID or label
    #[arg(long)]
    subject: Option<String>,
    /// The role of every subject (default: the kind's first)
    #[arg(long)]
    role: Option<String>,
    /// A column giving each row's role instead
    #[arg(long)]
    role_column: Option<String>,
    /// A measure and its column: `KD=KD (nM)`; again for more
    #[arg(long = "measure", value_name = "MEASURE=COLUMN")]
    measures: Vec<String>,
    /// Another column of the result row, and its column: `well=Well`; again for more
    #[arg(long = "column", value_name = "KEY=COLUMN")]
    columns: Vec<String>,
    /// A column to leave unused, though its name matches; again for more
    #[arg(long = "ignore", value_name = "COLUMN")]
    ignore: Vec<String>,
    /// Show what would be made and every problem, and make nothing
    #[arg(long)]
    dry_run: bool,
    /// Leave out the rows with problems, and import the rest
    #[arg(long)]
    skip_errors: bool,
    #[command(flatten)]
    f: FieldArgs,
}

/// What a new record holds.
#[derive(clap::Args, Default)]
pub struct FieldArgs {
    #[arg(long)]
    label: Option<String>,
    /// An entry's date, RFC 3339 (default: now)
    #[arg(long)]
    date: Option<String>,
    /// A key of the frontmatter: `identity.batch=B2`, `subjects=[{ref: LOT-…, role: sample}]`.
    /// Values are YAML; again for more
    #[arg(long = "set", value_name = "KEY=VALUE")]
    set: Vec<String>,
    /// The Markdown after the frontmatter
    #[arg(long)]
    body: Option<String>,
    /// The person recording it (default: Git's user.name)
    #[arg(long)]
    user: Option<String>,
}

impl FieldArgs {
    fn into_params(self, mut p: Map<String, Value>) -> Result<Map<String, Value>> {
        let mut set = Map::new();
        for kv in &self.set {
            let (k, v) = kv
                .split_once('=')
                .with_context(|| format!("--set {kv}: give KEY=VALUE"))?;
            set.insert(k.trim().to_string(), parse_value(v));
        }
        p.insert("set".into(), Value::Object(set));
        for (k, v) in [
            ("label", self.label),
            ("date", self.date),
            ("body", self.body),
            ("user", self.user),
        ] {
            if let Some(v) = v {
                p.insert(k.into(), Value::String(v));
            }
        }
        Ok(p)
    }
}

/// An error from a call, local or in the running Ox: its code, message and data.
struct CallError {
    code: String,
    message: String,
    data: Value,
}

/// Call a `logbook.*` method: in the running Ox for the vault, or in the vault opened here.
fn call(root: &Path, method: &str, params: Value) -> Result<std::result::Result<Value, CallError>> {
    let root =
        std::fs::canonicalize(root).with_context(|| format!("opening vault {}", root.display()))?;
    if let Some(inst) = ox_core::instance::find(&root) {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": "ox/logbook",
            "params": { "method": method, "params": params } });
        match ox_core::mcp::post_as(&inst.url, &inst.token, &body.to_string(), None) {
            Ok(Some(text)) => {
                let reply: Value = serde_json::from_str(text.trim())
                    .context("the running Ox gave an answer that is not JSON")?;
                if let Some(r) = reply.get("result") {
                    return Ok(Ok(r.clone()));
                }
                let e = &reply["error"];
                // An Ox that predates `ox logbook` does not know the method: answer here.
                if e["code"] != json!(-32601) {
                    return Ok(Err(CallError {
                        code: e["data"]["code"].as_str().unwrap_or("error").to_string(),
                        message: e["message"].as_str().unwrap_or("").to_string(),
                        data: e["data"]["data"].clone(),
                    }));
                }
            }
            Ok(None) => {}
            Err(e) => eprintln!("ox: the running Ox did not answer ({e}); opening the vault here"),
        }
    }
    let to_call = |e: ox_core::rpc::RpcError| CallError {
        code: e.code,
        message: e.message,
        data: e.data.unwrap_or(Value::Null),
    };
    // A question needs only the Logbook's tables, not every note parsed.
    if ox_core::logbook::ops::is_read(method) {
        let t = ox_core::logbook::Tables::open(&root)
            .map_err(|e| anyhow::anyhow!("{}: {}", root.display(), e))?;
        if let Some(r) = ox_core::logbook::ops::dispatch_read(&t, method, params.clone()) {
            return Ok(r.map_err(|e| to_call(e.into())));
        }
    }
    let v =
        ox_core::Vault::open(&root).with_context(|| format!("opening vault {}", root.display()))?;
    Ok(ox_core::rpc::dispatch(&v, method, params).map_err(to_call))
}

fn print_problems(problems: &[Problem]) {
    for p in problems {
        println!("{p}");
    }
}

fn problems_of(v: &Value) -> Vec<Problem> {
    // Problems are printed as they came: rebuild them from their JSON for the same lines.
    v.as_array()
        .map(|a| a.iter().filter_map(problem_from_json).collect())
        .unwrap_or_default()
}

fn problem_from_json(v: &Value) -> Option<Problem> {
    let rule = rules::Rule::from_code(v.get("rule")?.as_str()?).or_else(|| {
        rules::Rule::ALL
            .iter()
            .copied()
            .find(|r| r.name() == v["name"])
    })?;
    let mut p = Problem::new(rule, v.get("path")?.as_str()?, v.get("message")?.as_str()?);
    if let Some(l) = v.get("line").and_then(Value::as_u64) {
        p = p.at(
            l as usize,
            v.get("column").and_then(Value::as_u64).unwrap_or(0) as usize,
        );
    }
    if v.get("severity").and_then(Value::as_str) == Some("warning") {
        p = p.severity(rules::Severity::Warning);
    } else if v.get("severity").and_then(Value::as_str) == Some("error") {
        p = p.severity(rules::Severity::Error);
    }
    Some(p)
}

/// Print a refusal or other error, with the gate's problems when it gives them, and fail.
fn fail(e: CallError, json_out: bool) -> Result<()> {
    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(
                &json!({ "error": { "code": e.code, "message": e.message, "data": e.data } })
            )?
        );
        std::process::exit(1);
    }
    eprintln!("ox logbook: {}", e.message);
    let problems = problems_of(&e.data["problems"]);
    for p in problems.iter().filter(|p| p.is_error()) {
        eprintln!("  {p}");
    }
    std::process::exit(1);
}

fn print_written(r: &Value, verb: &str) {
    println!(
        "{verb} {} in {}",
        r["id"].as_str().unwrap_or(""),
        r["path"].as_str().unwrap_or("")
    );
    for a in r["also"].as_array().into_iter().flatten() {
        println!("updated {}", a.as_str().unwrap_or(""));
    }
    let problems = problems_of(&r["problems"]);
    if !problems.is_empty() {
        print_problems(&problems);
        eprintln!("{}", rules::summary(&problems));
    }
}

/// What an import would make, and its problems: `import --dry-run`.
/// `1 row`, `2 rows`.
fn count(n: &Value, one: &str) -> String {
    let n = n.as_u64().unwrap_or(0);
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn print_import_preview(r: &Value, skip: bool) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    println!(
        "sheet {}, its header on row {}: {} read, {} with nothing to take",
        text(&r["sheet"]),
        r["header"],
        count(&r["read"], "row"),
        r["empty"]
    );
    let m = &r["mapping"];
    let mut uses: Vec<(String, String)> = Vec::new();
    if let Some(c) = m["subject"].as_str() {
        uses.push((c.into(), "the subject".into()));
    }
    if let Some(c) = m["role_column"].as_str() {
        uses.push((c.into(), "the role".into()));
    }
    for key in ["measures", "columns"] {
        for (k, c) in m[key].as_object().into_iter().flatten() {
            uses.push((text(c), k.clone()));
        }
    }
    let width = uses
        .iter()
        .map(|(c, _)| c.chars().count())
        .max()
        .unwrap_or(0);
    for col in r["columns"].as_array().into_iter().flatten().map(text) {
        if col.is_empty() {
            continue;
        }
        let what = uses
            .iter()
            .find(|(c, _)| *c == col)
            .map_or("not used", |(_, w)| w.as_str());
        println!("  {col:width$}  -> {what}");
    }
    let subjects: Vec<String> = r["subjects"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| {
            let name = s["label"]
                .as_str()
                .unwrap_or(s["id"].as_str().unwrap_or(""));
            match s["role"].as_str() {
                Some(role) => format!("{name} ({role})"),
                None => name.to_string(),
            }
        })
        .collect();
    println!(
        "{}: {}",
        count(&json!(subjects.len()), "subject"),
        subjects.join(", ")
    );
    println!("{} of results", count(&r["table_rows"], "row"));
    for n in r["notes"].as_array().into_iter().flatten() {
        println!("note: {}", text(n));
    }
    let problems = r["problems"].as_array().cloned().unwrap_or_default();
    for p in &problems {
        let at = match (p["row"].as_u64().unwrap_or(0), p["column"].as_str()) {
            (0, _) => String::new(),
            (row, Some(c)) => format!("row {row}, {c}: "),
            (row, None) => format!("row {row}: "),
        };
        println!("{at}{}", text(&p["message"]));
    }
    let mapping_wrong = problems.iter().any(|p| p["row"] == json!(0));
    let n_problems = count(&json!(problems.len()), "problem");
    if problems.is_empty() {
        eprintln!("import: no problems");
    } else if mapping_wrong {
        eprintln!("import: {n_problems}: nothing would be made");
    } else if skip {
        eprintln!(
            "import: {n_problems}: their rows would be left out, and {} of results made",
            count(&r["kept"], "row")
        );
    } else {
        eprintln!(
            "import: {n_problems}: nothing would be made (--skip-errors leaves out their rows)"
        );
    }
}

/// A sealed entry's token, as `seal` reports it.
fn print_stamp(s: &Value) {
    if let Some(t) = s["time"].as_str() {
        println!("timestamped {t}");
    } else if s["waiting"] == json!(true) {
        let why = s["error"].as_str().unwrap_or("");
        if why.is_empty() {
            println!("not yet timestamped: the token is asked for again by `ox logbook timestamp`");
        } else {
            println!(
                "not yet timestamped ({why}): the token is asked for again by `ox logbook timestamp`"
            );
        }
    }
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// A result's value as written: `<0.1 nM`.
fn result_line(r: &Value) -> String {
    let q = text(r, "qualifier");
    let q = if q == "=" { "" } else { q };
    let value = match &r["value"] {
        Value::String(s) => s.clone(),
        v => v.to_string(),
    };
    format!(
        "{} = {q}{value} {} ({})",
        text(r, "measure"),
        text(r, "unit"),
        text(r, "subject")
    )
}

/// A method's name and params for a command.
fn request(cmd: LogbookCmd, describe_json: bool) -> Result<(&'static str, Value)> {
    let opt = |p: &mut Map<String, Value>, k: &str, v: Option<String>| {
        if let Some(v) = v {
            p.insert(k.into(), Value::String(v));
        }
    };
    Ok(match cmd {
        LogbookCmd::Init { folder, packs } => (
            "logbook.init",
            json!({ "dir": folder.unwrap_or_default(), "packs": packs }),
        ),
        LogbookCmd::New {
            kind,
            f,
            produced_by,
            from,
        } => {
            let mut p = Map::new();
            p.insert("kind".into(), Value::String(kind));
            opt(&mut p, "produced_by", produced_by);
            opt(&mut p, "from", from);
            ("logbook.new", Value::Object(f.into_params(p)?))
        }
        LogbookCmd::Derive {
            parent,
            relation,
            kind,
            f,
            produced_by,
        } => {
            let mut p = Map::new();
            p.insert("parent".into(), Value::String(parent));
            opt(&mut p, "relation", relation);
            opt(&mut p, "kind", kind);
            opt(&mut p, "produced_by", produced_by);
            ("logbook.derive", Value::Object(f.into_params(p)?))
        }
        LogbookCmd::Seal { id } => ("logbook.seal", json!({ "id": id })),
        LogbookCmd::Timestamp { ids } => ("logbook.timestamp", json!({ "ids": ids })),
        LogbookCmd::Attach {
            id,
            file,
            table,
            name,
        } => {
            use base64::Engine;
            let bytes =
                std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let name = name.unwrap_or_else(|| {
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
            (
                "logbook.attach",
                json!({ "id": id, "name": name, "table": table,
                        "data": base64::engine::general_purpose::STANDARD.encode(bytes) }),
            )
        }
        LogbookCmd::Import(a) => {
            let ImportArgs {
                file,
                kind,
                sheet,
                header,
                subject,
                role,
                role_column,
                measures,
                columns,
                ignore,
                dry_run,
                skip_errors,
                f,
            } = *a;
            use base64::Engine;
            let bytes =
                std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let pairs = |flag: &str, items: &[String]| -> Result<Map<String, Value>> {
                let mut m = Map::new();
                for kv in items {
                    let (k, v) = kv
                        .split_once('=')
                        .with_context(|| format!("--{flag} {kv}: give NAME=COLUMN"))?;
                    m.insert(k.trim().to_string(), Value::String(v.trim().to_string()));
                }
                Ok(m)
            };
            let mut mapping = json!({
                "measures": pairs("measure", &measures)?,
                "columns": pairs("column", &columns)?,
                "ignore": ignore,
            });
            for (k, v) in [
                ("sheet", sheet),
                ("subject", subject),
                ("role", role),
                ("role_column", role_column),
            ] {
                if let Some(v) = v {
                    mapping[k] = Value::String(v);
                }
            }
            if let Some(h) = header {
                mapping["header"] = json!(h);
            }
            let mut p = Map::new();
            p.insert("kind".into(), Value::String(kind));
            p.insert("name".into(), Value::String(name));
            p.insert(
                "data".into(),
                Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)),
            );
            p.insert("mapping".into(), mapping);
            p.insert("skip".into(), Value::Bool(skip_errors));
            let method = if dry_run {
                "logbook.import_preview"
            } else {
                "logbook.import"
            };
            (method, Value::Object(f.into_params(p)?))
        }
        LogbookCmd::Supersede { id, reason, f } => {
            let mut p = Map::new();
            p.insert("id".into(), Value::String(id));
            p.insert("reason".into(), Value::String(reason));
            ("logbook.supersede", Value::Object(f.into_params(p)?))
        }
        LogbookCmd::Fmt { check } => ("logbook.fmt", json!({ "check": check })),
        LogbookCmd::Log {
            id,
            depth,
            kinds,
            drafts,
        } => (
            "logbook.log",
            json!({ "id": id, "depth": depth, "kinds": kinds, "drafts": drafts }),
        ),
        LogbookCmd::Lineage { id, depth } => {
            ("logbook.lineage", json!({ "id": id, "depth": depth }))
        }
        LogbookCmd::Matrix {
            kinds,
            entry_kinds,
            measures,
            tag,
        } => (
            "logbook.matrix",
            json!({ "entity_kinds": kinds, "entry_kinds": entry_kinds,
                    "measures": measures, "tag": tag }),
        ),
        LogbookCmd::Describe { kind } => (
            "logbook.describe",
            json!({ "kind": kind, "json": describe_json }),
        ),
        LogbookCmd::Verify => ("logbook.verify", json!({})),
        LogbookCmd::List => ("logbook.list", json!({})),
        LogbookCmd::Lfs => ("logbook.lfs", json!({})),
        LogbookCmd::Hook { .. } => unreachable!("run handles hooks itself"),
    })
}

/// Run `ox logbook …` in the vault `vault`, in the logbook holding the folder `inside` when
/// there is more than one.
pub fn run(
    cmd: LogbookCmd,
    vault: Option<PathBuf>,
    inside: Option<String>,
    json_out: bool,
) -> Result<()> {
    if let LogbookCmd::Hook { name, args } = &cmd {
        return hook(name, args);
    }
    let root = vault.unwrap_or_else(|| PathBuf::from("."));
    let check = matches!(cmd, LogbookCmd::Fmt { check: true });
    let (method, mut params) = request(cmd, json_out)?;
    if let (Some(i), Some(p)) = (inside, params.as_object_mut()) {
        p.insert("at".into(), Value::String(i));
    }
    let skip = params["skip"] == json!(true);
    let r = match call(&root, method, params)? {
        Ok(r) => r,
        Err(e) => return fail(e, json_out),
    };
    // What fails a check: a problem from verify, a record fmt --check would change, a problem
    // that would stop an import.
    let failed = match method {
        "logbook.verify" => r["errors"].as_u64().unwrap_or(0) > 0,
        "logbook.import_preview" => r["problems"]
            .as_array()
            .is_some_and(|ps| ps.iter().any(|p| !skip || p["row"] == json!(0))),
        "logbook.fmt" => check && r["paths"].as_array().is_some_and(|a| !a.is_empty()),
        _ => false,
    };
    if json_out {
        println!("{}", serde_json::to_string_pretty(&r)?);
    } else {
        print_result(method, &r, check, skip);
    }
    if failed {
        std::process::exit(1);
    }
    Ok(())
}

fn print_result(method: &str, r: &Value, check: bool, skip: bool) {
    match method {
        "logbook.init" => {
            for f in r["files"].as_array().into_iter().flatten() {
                println!("wrote {}", f.as_str().unwrap_or(""));
            }
        }
        "logbook.new" | "logbook.derive" | "logbook.supersede" => print_written(r, "made"),
        "logbook.seal" => {
            print_written(r, "sealed");
            print_stamp(&r["stamp"]);
        }
        "logbook.import_preview" => print_import_preview(r, skip),
        "logbook.import" => {
            print_written(r, "made");
            println!(
                "with a result table of {} ({})",
                count(&r["rows"], "row"),
                r["blob"].as_str().unwrap_or("")
            );
            let left: Vec<String> = r["left_out"]
                .as_array()
                .into_iter()
                .flatten()
                .map(Value::to_string)
                .collect();
            match left.as_slice() {
                [] => {}
                [row] => println!("left out for its problems: row {row} of the file"),
                rows => println!(
                    "left out for their problems: rows {} of the file",
                    rows.join(", ")
                ),
            }
        }
        "logbook.timestamp" => {
            for s in r["stamped"].as_array().into_iter().flatten() {
                println!("timestamped {}  {}", text(s, "id"), text(s, "time"));
            }
            let waiting = r["waiting"].as_array().map_or(0, Vec::len);
            if waiting > 0 {
                eprintln!(
                    "{waiting} sealed {} not yet timestamped: {}",
                    if waiting == 1 { "entry" } else { "entries" },
                    text(r, "error")
                );
            }
        }
        "logbook.attach" => {
            println!("stored {}", text(r, "blob"));
            print_written(r, "attached to");
        }
        "logbook.fmt" => {
            // As `ox-gate fmt` says it.
            for p in r["paths"].as_array().into_iter().flatten() {
                let p = p.as_str().unwrap_or("");
                if check {
                    println!("{p}: not in canonical form");
                } else {
                    println!("formatted {p}");
                }
            }
        }
        "logbook.log" => {
            for i in r.as_array().into_iter().flatten() {
                let e = &i["entry"];
                let mut line = format!(
                    "{}  {}  {}",
                    text(e, "date"),
                    text(e, "id"),
                    text(e, "kind")
                );
                if !text(e, "label").is_empty() {
                    line.push_str(&format!("  {}", text(e, "label")));
                }
                if text(e, "status") == "draft" {
                    line.push_str("  (draft)");
                }
                if let Some(s) = i["superseded_by"].as_str() {
                    line.push_str(&format!("  superseded by {s}"));
                }
                if i["generation"].as_u64().unwrap_or(0) > 0 {
                    line.push_str(&format!(
                        "  via {} (generation {})",
                        text(i, "via"),
                        i["generation"]
                    ));
                }
                println!("{line}");
                for res in i["results"].as_array().into_iter().flatten() {
                    println!("    {}", result_line(res));
                }
            }
        }
        "logbook.lineage" => {
            for n in r["nodes"].as_array().into_iter().flatten() {
                let rec = &n["record"];
                println!(
                    "{:>3}  {}  {}  {}",
                    n["generation"],
                    text(rec, "id"),
                    text(rec, "kind"),
                    text(rec, "label")
                );
            }
            for e in r["edges"].as_array().into_iter().flatten() {
                let q = text(e, "qualifier");
                let q = if q.is_empty() {
                    String::new()
                } else {
                    format!(" {q}")
                };
                println!(
                    "     {} --{}{q}--> {}",
                    text(e, "from"),
                    text(e, "key"),
                    text(e, "to")
                );
            }
        }
        "logbook.matrix" => print!("{}", text(r, "csv")),
        "logbook.lfs" => {
            for f in r["files"].as_array().into_iter().flatten() {
                println!("wrote {}", f.as_str().unwrap_or(""));
            }
            if r["installed"] != json!(true) {
                eprintln!(
                    "git-lfs is not installed here: install it, and run `git lfs install`, before committing blobs"
                );
            }
        }
        "logbook.describe" => print!("{}", text(r, "text")),
        "logbook.verify" => {
            let problems = problems_of(&r["problems"]);
            print_problems(&problems);
            if r["history"] == json!(false) {
                eprintln!("verify: not in a Git repository: its history is not checked");
            }
            eprintln!("verify: {}", rules::summary(&problems));
        }
        "logbook.list" => {
            for b in r.as_array().into_iter().flatten() {
                let dir = text(b, "dir");
                println!("{}", if dir.is_empty() { "/ (the vault)" } else { dir });
                for k in b["kinds"].as_array().into_iter().flatten() {
                    println!(
                        "  {}  {}  {}",
                        text(k, "kind"),
                        text(k, "type"),
                        text(k, "title")
                    );
                }
                print_problems(&problems_of(&b["problems"]));
            }
        }
        _ => {}
    }
}
