mod logbook;
mod plugin;
mod serve;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use ox_core::{Vault, hotkeys, rpc, switcher};
use std::path::PathBuf;
use std::time::Instant;

/// Ox: a keyboard-first editor for a folder of Markdown and HTML notes.
///
/// Run `ox [VAULT]` to open a vault in an app window.
#[derive(Parser)]
#[command(name = "ox", version = ox_core::build_version(), args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Vault folder (default: the current folder)
    vault: Option<PathBuf>,
    /// Start without the outside plugins in .ox/extensions/
    #[arg(long)]
    no_extensions: bool,
}

#[derive(Subcommand)]
enum Cmd {
    /// Serve the editor on localhost (and open it with --open)
    Serve {
        /// Vault folder (default: the current folder)
        vault: Option<PathBuf>,
        #[arg(long, default_value_t = 7700)]
        port: u16,
        /// Open the editor in an app window
        #[arg(long)]
        open: bool,
        /// Serve the UI from this folder instead of the built-in copy (for UI development)
        #[arg(long)]
        ui_dir: Option<PathBuf>,
        /// Access token (default: random). Clients must pass it to connect.
        #[arg(long, env = "OX_TOKEN")]
        token: Option<String>,
        /// Start without the outside plugins in .ox/extensions/
        #[arg(long)]
        no_extensions: bool,
    },
    /// Build the index and print statistics
    Index {
        vault: Option<PathBuf>,
        /// Delete and rebuild the full-text index (.ox/index.sqlite)
        #[arg(long)]
        rebuild: bool,
        #[arg(long)]
        json: bool,
        /// List links that resolve to no file
        #[arg(long)]
        unresolved: bool,
    },
    /// Full-text search, with filters: tag:#x path:folder file:name kind:html field=value
    Search {
        query: String,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Search note names, aliases and headings like the quick switcher
    Find {
        query: String,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Write .ox/config.toml and .ox/keymap.toml, importing Obsidian's settings and hotkeys
    Init {
        vault: Option<PathBuf>,
        /// Overwrite existing files
        #[arg(long)]
        force: bool,
    },
    /// Keep this machine's own files (Ox's index, layout, conversations…) out of Git
    ///
    /// Writes .ox/.gitignore, or brings Ox's block in it up to date: its lines between
    /// `# >>> ox gitignore` and `# <<< ox gitignore`. Your own lines outside them are kept, and
    /// settings meant for every device (.ox/config.toml, keymap.toml, templates…) stay in Git.
    /// Run it again after updating Ox. It also says which of these files Git already tracks.
    Gitignore {
        /// Vault folder (default: the current folder)
        vault: Option<PathBuf>,
        /// Change nothing: exit with status 1 if the file is missing or its patterns are out of
        /// date, or Git tracks one of these files
        #[arg(long)]
        check: bool,
    },
    /// Make, check and try plugins of your own (the plugin standard)
    #[command(subcommand)]
    Plugin(plugin::PluginCmd),
    /// Call one core RPC method and print the JSON result, e.g. `ox rpc note.read '{"path":"a.md"}'`
    Rpc {
        method: String,
        params: Option<String>,
        #[arg(long, short)]
        vault: Option<PathBuf>,
    },
    /// MCP server for agents (Claude Code): `ox mcp` speaks MCP on stdin/stdout
    Mcp {
        #[command(subcommand)]
        cmd: Option<McpCmd>,
        #[arg(long, short)]
        vault: Option<PathBuf>,
    },
    /// A stand-in ACP agent for Ox's own tests, on standard input and output (see
    /// ox_core::testacp for what it does with a question).
    #[command(hide = true)]
    TestAcp,
    /// A stand-in Jupyter kernel for Ox's own tests: prints the code it is given; `1/0` raises
    /// an error and `fig` shows a Plotly figure. With --widgets, `widgets` shows a slider that
    /// prints into an Output widget.
    #[cfg(feature = "kernels")]
    #[command(hide = true)]
    TestKernel {
        connection_file: PathBuf,
        #[arg(long)]
        widgets: bool,
    },
    /// Capture text, a picture or stdin into the vault's inbox, for the next review
    ///
    /// `ox capture "Call Bob"`, `ox capture --file page.jpg "typed up later"`, or
    /// `echo idea | ox capture`. A line that begins with [ ] is a task.
    Capture {
        /// The text (default: stdin, when it is not a terminal)
        text: Vec<String>,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        /// A picture or other file to capture with it
        #[arg(long, short)]
        file: Option<PathBuf>,
        /// Where it came from, kept as `source:` in the capture
        #[arg(long, default_value = "cli")]
        source: String,
    },
    /// Check notes' frontmatter, schemas and tags, like the MCP `validate` tool, and the
    /// records and settings of the vault's logbooks
    Validate {
        /// A note (default: every note)
        path: Option<String>,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        /// The Logbook's gate over Git commits, `OLD..NEW` (or every commit up to one), as CI
        /// runs it: what changed in sealed entries and locked keys, and every rule at NEW
        #[arg(long, value_name = "OLD..NEW")]
        range: Option<String>,
        /// The problems as JSON
        #[arg(long)]
        json: bool,
    },
    /// The Logbook: records of entities and entries, sealed when done (`ox logbook --help`)
    Logbook {
        #[command(subcommand)]
        cmd: logbook::LogbookCmd,
        #[arg(long, short, global = true)]
        vault: Option<PathBuf>,
        /// The logbook holding this folder of the vault, when there is more than one
        #[arg(long = "in", value_name = "FOLDER", global = true)]
        inside: Option<String>,
        /// The answer as JSON
        #[arg(long, global = true)]
        json: bool,
    },
    /// Export a note as GitHub-flavored Markdown, CommonMark, HTML or PDF
    ///
    /// HTML keeps maths as TeX (the editor typesets it when exporting from the app); PDF needs
    /// Chrome or Chromium (or OX_CHROME).
    Export {
        /// The note, as a vault path or a name
        note: String,
        /// gfm, commonmark, html or pdf
        #[arg(long, short, default_value = "gfm")]
        format: String,
        /// Output file (default: the note's name in your Downloads folder); `-` prints to stdout
        #[arg(long, short)]
        output: Option<PathBuf>,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        /// Keep the YAML frontmatter (Markdown formats)
        #[arg(long)]
        frontmatter: bool,
        /// Leave embedded notes as links instead of copying them in
        #[arg(long)]
        no_embeds: bool,
        /// Keep tasks/query/timeline blocks as code instead of their results
        #[arg(long)]
        no_queries: bool,
        /// No title heading (HTML and PDF)
        #[arg(long)]
        no_title: bool,
        /// 3DMD: render at this depth (untagged content and depth N or less, tags removed)
        #[arg(long)]
        depth: Option<u32>,
        /// Leave citations as written: no formatting, no bibliography, no references file
        #[arg(long)]
        no_citations: bool,
        /// Keep comments, as footnotes (they are left out without this)
        #[arg(long)]
        comments: bool,
    },
    /// Run a program on a note with the options under its name in the note's frontmatter
    ///
    /// With `pandoc: {to: revealjs, standalone: true, output: "${this.stem}.html"}` in the
    /// frontmatter of Talk.md, `ox send-to pandoc Talk` runs `pandoc --to revealjs --standalone
    /// --output Talk.html Talk.md` in the note's folder. Only programs the Send to plugin allows
    /// ([plugins.sendto] in .ox/config.toml; Pandoc unless set otherwise).
    SendTo {
        /// The program: its key in the frontmatter, such as pandoc
        program: String,
        /// The note, as a vault path or a name
        note: String,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        /// Print the command line (and the folder it runs in) instead of running it
        #[arg(long, short = 'n')]
        dry_run: bool,
        /// More arguments for the program, after `--`; they go before the note's file
        #[arg(last = true)]
        extra: Vec<String>,
    },
}

#[derive(Subcommand)]
enum McpCmd {
    /// Register `ox mcp` for this vault with Claude Code (`claude mcp add`)
    Install {
        #[arg(long, short)]
        vault: Option<PathBuf>,
        /// local: when Claude Code runs in the vault folder; user: everywhere; project: .mcp.json in the vault
        #[arg(long, default_value = "local")]
        scope: String,
        /// Server name in Claude Code
        #[arg(long, default_value = "ox")]
        name: String,
        /// Print the command instead of running it
        #[arg(long)]
        dry_run: bool,
    },
    /// Show whether an Ox is running for the vault and how agents reach it
    Status {
        #[arg(long, short)]
        vault: Option<PathBuf>,
    },
}

fn vault_path(p: Option<PathBuf>) -> PathBuf {
    p.unwrap_or_else(|| PathBuf::from("."))
}

fn open_vault(p: Option<PathBuf>) -> Result<std::sync::Arc<Vault>> {
    let path = vault_path(p);
    Vault::open(&path).with_context(|| format!("opening vault {}", path.display()))
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let cmd = cli.cmd.unwrap_or(Cmd::Serve {
        vault: cli.vault,
        port: 7700,
        open: true,
        ui_dir: None,
        token: None,
        no_extensions: cli.no_extensions,
    });
    match cmd {
        Cmd::Serve {
            vault,
            port,
            open,
            ui_dir,
            token,
            no_extensions,
        } => {
            let v = open_vault(vault)?;
            if no_extensions {
                v.extensions.turn_off();
            }
            eprintln!(
                "ox: indexed {} files ({} notes) in {} ms",
                v.index().files.len(),
                v.index().note_count(),
                v.scan_ms
            );
            let rt = tokio::runtime::Runtime::new()?;
            rt.block_on(serve::serve(v, port, token, ui_dir, open))
        }
        Cmd::Index {
            vault,
            rebuild,
            json,
            unresolved: list_unresolved,
        } => {
            let started = Instant::now();
            let v = open_vault(vault)?;
            let fts_started = Instant::now();
            if !list_unresolved {
                if rebuild {
                    v.rebuild_search()?;
                } else {
                    v.ensure_search();
                }
            }
            let fts_ms = fts_started.elapsed().as_millis() as u64;
            let (fts_ready, fts_docs, fts_error) = v.search_status();
            // The Logbook's tables, in the same file (rebuilt with it: the file was deleted).
            let logbooks = v.logbooks().len();
            let lb_started = Instant::now();
            let lb_records = if list_unresolved {
                Ok(0)
            } else {
                v.ensure_logbook_tables()
            };
            let lb_ms = lb_started.elapsed().as_millis() as u64;
            let idx = v.index();
            let (mut links, mut headings, mut tags, mut fm_errors, mut tasks) =
                (0, 0, std::collections::BTreeSet::new(), Vec::new(), 0);
            for e in idx.files.values() {
                if let Some(n) = &e.note {
                    tasks += n.items.iter().filter(|i| i.task.is_some()).count();
                    links += n.links.len();
                    headings += n.headings.len();
                    tags.extend(n.tags.iter().cloned());
                    if let Some(err) = &n.frontmatter_error {
                        fm_errors.push(format!("{}: {}", e.path, err.lines().next().unwrap_or("")));
                    }
                }
            }
            let unresolved_list: Vec<(String, u32, String)> = idx
                .files
                .values()
                .filter_map(|e| e.note.as_ref().map(|n| (e, n)))
                .flat_map(|(e, n)| n.links.iter().map(move |l| (e, l)))
                .filter(|(e, l)| {
                    !l.target.is_empty() && ox_core::links::resolve_link(&idx, l, &e.path).is_none()
                })
                .map(|(e, l)| (e.path.clone(), l.line + 1, l.target.clone()))
                .collect();
            let unresolved = unresolved_list.len();
            if list_unresolved {
                for (path, line, target) in &unresolved_list {
                    println!("{path}:{line}\t{target}");
                }
                return Ok(());
            }
            let stats = serde_json::json!({
                "root": v.root(), "files": idx.files.len(), "notes": idx.note_count(), "folders": idx.folders.len(),
                "links": links, "unresolved_links": unresolved, "headings": headings, "tags": tags.len(),
                "frontmatter_errors": fm_errors.len(), "scan_ms": v.scan_ms, "total_ms": started.elapsed().as_millis() as u64,
                "tasks": tasks, "fts_ready": fts_ready, "fts_docs": fts_docs, "fts_ms": fts_ms, "fts_error": fts_error,
                "logbooks": logbooks, "logbook_records": lb_records.as_ref().ok(), "logbook_ms": lb_ms,
                "logbook_error": lb_records.as_ref().err().map(|e| e.to_string()),
            });
            if json {
                println!("{}", serde_json::to_string_pretty(&stats)?);
            } else {
                println!("vault       {}", v.root().display());
                println!(
                    "files       {} ({} notes, {} folders)",
                    idx.files.len(),
                    idx.note_count(),
                    idx.folders.len()
                );
                println!("links       {links} ({unresolved} unresolved)");
                println!("headings    {headings}");
                println!("tags        {}", tags.len());
                println!("tasks       {tasks}");
                println!("scan        {} ms", v.scan_ms);
                match fts_error {
                    Some(e) => println!("full text   {e}"),
                    None => println!(
                        "full text   {fts_docs} notes in .ox/index.sqlite ({} in {fts_ms} ms)",
                        if rebuild {
                            "rebuilt"
                        } else if fts_ready {
                            "synced"
                        } else {
                            "not ready"
                        }
                    ),
                }
                if logbooks > 0 {
                    match &lb_records {
                        Ok(n) => println!(
                            "logbooks    {logbooks}, {n} records in .ox/index.sqlite ({lb_ms} ms)"
                        ),
                        Err(e) => println!("logbooks    {logbooks}: {e}"),
                    }
                }
                for e in fm_errors.iter().take(10) {
                    println!("frontmatter error: {e}");
                }
                if fm_errors.len() > 10 {
                    println!("… and {} more frontmatter errors", fm_errors.len() - 10);
                }
            }
            Ok(())
        }
        Cmd::Search {
            query,
            vault,
            limit,
        } => {
            let v = open_vault(vault)?;
            v.ensure_search();
            let started = Instant::now();
            let r = v.search(&query, limit);
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            for h in &r.hits {
                println!("{}", h.path);
                for m in h.matches.iter().take(3) {
                    println!("  {:>5}: {}", m.line + 1, m.text.trim());
                }
            }
            eprintln!(
                "{} notes ({}) in {ms:.1} ms",
                r.total,
                if r.indexed { "full-text index" } else { "scan" }
            );
            Ok(())
        }
        Cmd::Find {
            query,
            vault,
            limit,
        } => {
            let v = open_vault(vault)?;
            let idx = v.index();
            let started = Instant::now();
            let hits = switcher::query(
                &idx,
                &query,
                &switcher::Options {
                    limit,
                    ..Default::default()
                },
            );
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            for h in &hits {
                match h.kind {
                    "file" => println!("{:>6}  {}", h.score, h.path),
                    k => println!(
                        "{:>6}  {}  ({k}: {})",
                        h.score,
                        h.path,
                        h.detail.as_deref().unwrap_or("")
                    ),
                }
            }
            eprintln!("{} results in {ms:.2} ms", hits.len());
            Ok(())
        }
        Cmd::Init { vault, force } => {
            let v = open_vault(vault)?;
            let cfg_path = v.root().join(".ox/config.toml");
            if cfg_path.exists() && !force {
                println!("kept     .ox/config.toml (exists; --force overwrites)");
            } else {
                v.write(
                    ".ox/config.toml",
                    &ox_core::config::to_toml(&v.config()),
                    None,
                    true,
                )?;
                println!("wrote    .ox/config.toml");
            }
            let km_path = v.root().join(".ox/keymap.toml");
            match std::fs::read_to_string(v.root().join(".obsidian/hotkeys.json")) {
                Ok(_) if km_path.exists() && !force => {
                    println!("kept     .ox/keymap.toml (exists; --force overwrites)")
                }
                Ok(json) => {
                    let imp = hotkeys::import_obsidian(&json).map_err(anyhow::Error::msg)?;
                    let text = hotkeys::keymap_toml(
                        &imp.bindings,
                        &imp.skipped,
                        &format!(
                            "Imported from .obsidian/hotkeys.json on {}.",
                            Vault::today()
                        ),
                    );
                    v.write(".ox/keymap.toml", &text, None, true)?;
                    println!(
                        "wrote    .ox/keymap.toml ({} commands imported, {} without an Ox equivalent)",
                        imp.bindings.len(),
                        imp.skipped.len()
                    );
                }
                Err(_) => {
                    println!("skipped  .ox/keymap.toml (no .obsidian/hotkeys.json to import)")
                }
            }
            match v.vimrc() {
                Some((p, _)) => println!("vimrc    {p}"),
                None => println!("vimrc    none (create .ox/vimrc to add mappings)"),
            }
            Ok(())
        }
        Cmd::Gitignore { vault, check } => gitignore(vault, check),
        Cmd::TestAcp => {
            ox_core::testacp::run();
            Ok(())
        }
        #[cfg(feature = "kernels")]
        Cmd::TestKernel {
            connection_file,
            widgets: true,
        } => ox_core::testkernel::run(&connection_file).map_err(anyhow::Error::msg),
        #[cfg(feature = "kernels")]
        Cmd::TestKernel {
            connection_file, ..
        } => test_kernel(&connection_file),
        Cmd::Mcp { cmd: None, vault } => {
            ox_core::mcp::run_stdio(&vault_path(vault))?;
            Ok(())
        }
        Cmd::Mcp {
            cmd:
                Some(McpCmd::Install {
                    vault,
                    scope,
                    name,
                    dry_run,
                }),
            vault: outer,
        } => {
            let root = std::fs::canonicalize(vault_path(vault.or(outer)))?;
            let exe = std::env::current_exe()?;
            let args = ox_core::mcp::install_args(&exe, &root, &scope, &name);
            let line = std::iter::once("claude".to_string())
                .chain(args.iter().cloned())
                .map(|a| ox_core::mcp::shell_quote(&a))
                .collect::<Vec<_>>()
                .join(" ");
            if dry_run || ox_core::mcp::find_claude().is_none() {
                if !dry_run {
                    eprintln!(
                        "Claude Code (`claude`) is not on PATH. Run this once it is installed:"
                    );
                }
                println!("{line}");
                if scope == "local" {
                    eprintln!(
                        "(run it in {}; the local scope applies to that folder)",
                        root.display()
                    );
                }
                return Ok(());
            }
            match ox_core::mcp::install(&root, &scope, &name) {
                Ok(out) => {
                    println!("{out}");
                    println!(
                        "Claude Code now has the `{name}` MCP server for {} ({scope} scope).",
                        root.display()
                    );
                    Ok(())
                }
                Err(e) => bail!("{e}\nThe command was: {line}"),
            }
        }
        Cmd::Mcp {
            cmd: Some(McpCmd::Status { vault }),
            vault: outer,
        } => {
            let root = std::fs::canonicalize(vault_path(vault.or(outer)))?;
            match ox_core::instance::find(&root) {
                Some(i) => println!(
                    "Ox is running for {} (pid {}); MCP at {}",
                    i.root, i.pid, i.url
                ),
                None => println!(
                    "No Ox is running for {}; `ox mcp` will answer from the vault directly (no editor tools).",
                    root.display()
                ),
            }
            match ox_core::mcp::find_claude() {
                Some(p) => println!("Claude Code: {}", p.display()),
                None => println!("Claude Code: not found on PATH"),
            }
            Ok(())
        }
        Cmd::Export {
            note,
            format,
            output,
            vault,
            frontmatter,
            no_embeds,
            no_queries,
            no_title,
            depth,
            no_citations,
            comments,
        } => {
            use ox_core::export;
            let v = open_vault(vault)?;
            let fmt = export::Format::parse(&format).with_context(|| {
                format!("unknown format {format:?}: use gfm, commonmark, html or pdf")
            })?;
            let path = {
                let idx = v.index();
                idx.resolve(&note, "")
                    .with_context(|| format!("no note {note:?} in {}", v.root().display()))?
            };
            let opts = export::Options {
                frontmatter,
                embeds: !no_embeds,
                queries: !no_queries,
                title: !no_title,
                depth,
                citations: !no_citations,
                comments,
            };
            let r = export::render(&v, &path, fmt, &opts)?;
            if output.as_deref() == Some(std::path::Path::new("-")) {
                if fmt == export::Format::Pdf {
                    bail!("a PDF cannot go to stdout: give a file with --output");
                }
                print!("{}", r.text);
                return Ok(());
            }
            let out = match output {
                Some(o) => o,
                None => export::target("", &path, fmt)?,
            };
            export::save(&out, fmt, &r.text).map_err(anyhow::Error::msg)?;
            eprintln!("Exported {path} to {}", out.display());
            if !no_citations
                && let Some(refs) =
                    export::save_references(&v, &out, fmt, &r.text).map_err(anyhow::Error::msg)?
            {
                eprintln!("The cited references are in {}", refs.display());
            }
            Ok(())
        }
        Cmd::SendTo {
            program,
            note,
            vault,
            dry_run,
            extra,
        } => {
            use ox_core::sendto;
            let v = open_vault(vault)?;
            let path = {
                let idx = v.index();
                idx.resolve(&note, "")
                    .with_context(|| format!("no note {note:?} in {}", v.root().display()))?
            };
            let inv = sendto::plan(&v, &path, &program, &extra)?;
            let cd = format!("cd {}", sendto::quote(&inv.cwd.to_string_lossy()));
            if dry_run {
                println!("{cd} && {}", inv.line);
                return Ok(());
            }
            eprintln!("{cd} && {}", inv.line);
            let status = std::process::Command::new(&inv.command)
                .args(&inv.args)
                .current_dir(&inv.cwd)
                .status()
                .map_err(|e| sendto::spawn_problem(&inv, &e))?;
            if !status.success() {
                std::process::exit(status.code().unwrap_or(1));
            }
            if let Some(o) = inv.output.as_ref().filter(|o| o.exists()) {
                eprintln!("Wrote {}", o.display());
            }
            Ok(())
        }
        Cmd::Capture {
            text,
            vault,
            file,
            source,
        } => {
            use std::io::{IsTerminal, Read};
            let root = vault_path(vault);
            if !root.is_dir() {
                bail!("{} is not a folder", root.display());
            }
            let mut text = text.join(" ");
            if text.is_empty() && file.is_none() && !std::io::stdin().is_terminal() {
                std::io::stdin().read_to_string(&mut text)?;
            }
            let bytes = match &file {
                Some(f) => {
                    Some(std::fs::read(f).with_context(|| format!("reading {}", f.display()))?)
                }
                None => None,
            };
            let ext = file
                .as_ref()
                .and_then(|f| f.extension())
                .map(|e| e.to_string_lossy().to_string());
            if bytes.is_some() && ext.is_none() {
                bail!("the file needs an extension, such as .jpg");
            }
            let f = bytes.as_deref().zip(ext.as_deref()).map(|(b, e)| (e, b));
            let c = ox_core::inbox::capture_direct(&root, &text, &source, f)?;
            println!("{}", c.path);
            if let Some(a) = c.attachment {
                println!("{a}");
            }
            Ok(())
        }
        Cmd::Logbook {
            cmd,
            vault,
            inside,
            json,
        } => logbook::run(cmd, vault, inside, json),
        Cmd::Validate {
            path,
            vault,
            range,
            json,
        } => validate(vault, path, range, json),
        Cmd::Plugin(cmd) => plugin::run(cmd),
        Cmd::Rpc {
            method,
            params,
            vault,
        } => {
            if method == "extensions.allow" {
                bail!("a plugin is allowed by its user, in Ox: Settings → Plugins");
            }
            let v = open_vault(vault)?;
            if method.starts_with("search.") || method == "links.unlinked" {
                v.ensure_search();
            }
            let p = match params {
                Some(s) => serde_json::from_str(&s).context("params must be JSON")?,
                None => serde_json::Value::Null,
            };
            match rpc::dispatch(&v, &method, p) {
                Ok(r) => {
                    println!("{}", serde_json::to_string_pretty(&r)?);
                    Ok(())
                }
                Err(e) => bail!("{}: {}", e.code, e.message),
            }
        }
    }
}

/// `ox validate`: Ox's checks of notes, with the Logbook's among them (each with its rule's
/// code), and the logbooks' own settings; or, with a range, the Logbook's gate over commits.
fn validate(
    vault: Option<PathBuf>,
    path: Option<String>,
    range: Option<String>,
    json: bool,
) -> Result<()> {
    use ox_core::lint::{Diagnostic, Severity};
    use ox_core::ox_logbook::rules;
    if let Some(range) = range {
        let root = std::fs::canonicalize(vault_path(vault))?;
        let problems = ox_core::ox_logbook::source::check_range(&root, &range)
            .map_err(|e| anyhow::anyhow!(e))?;
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&rules::to_json(&problems))?
            );
        } else {
            for p in &problems {
                println!("{p}");
            }
            eprintln!("validate: {}", rules::summary(&problems));
        }
        if problems.iter().any(rules::Problem::is_error) {
            std::process::exit(1);
        }
        return Ok(());
    }
    let v = open_vault(vault)?;
    let mut all: Vec<(String, Vec<Diagnostic>)> = match &path {
        Some(p) => vec![(p.clone(), v.lint(p, None)?.diagnostics)],
        None => v.lint_all(),
    };
    if path.is_none() {
        // A logbook's config and kinds are not notes: their problems come from the logbook.
        for p in v.logbook_setting_problems() {
            let path = p.path.clone();
            let d = ox_core::logbook::guard::diagnostic(&p);
            match all.iter_mut().find(|(q, _)| *q == path) {
                Some((_, ds)) => ds.push(d),
                None => all.push((path, vec![d])),
            }
        }
        all.sort_by(|a, b| a.0.cmp(&b.0));
    }
    all.retain(|(_, ds)| !ds.is_empty());
    let errors = all
        .iter()
        .flat_map(|(_, ds)| ds)
        .filter(|d| d.severity == Severity::Error)
        .count();
    let count: usize = all.iter().map(|(_, ds)| ds.len()).sum();
    if json {
        let files: Vec<_> = all
            .iter()
            .map(|(p, ds)| serde_json::json!({ "path": p, "diagnostics": ds }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "files": files, "errors": errors, "warnings": count - errors,
            }))?
        );
    } else {
        for (p, ds) in &all {
            for d in ds {
                let sev = if d.severity == Severity::Error {
                    "error"
                } else {
                    "warning"
                };
                let code = d
                    .code
                    .as_deref()
                    .map(|c| format!(" {c}"))
                    .unwrap_or_default();
                println!(
                    "{p}:{}:{}: {sev}{code}: {}",
                    d.line + 1,
                    d.col + 1,
                    d.message
                );
            }
        }
    }
    if count > 0 {
        std::process::exit(1);
    }
    Ok(())
}

/// `ox gitignore`: Ox's block in `.ox/.gitignore`, written or brought up to date (or, with
/// `--check`, only looked at), and the machine's files that Git tracks all the same.
fn gitignore(vault: Option<PathBuf>, check: bool) -> Result<()> {
    use ox_core::git::ignore::{self, FILE};
    let root = vault_path(vault);
    if !root.is_dir() {
        bail!("{} is not a folder", root.display());
    }
    let u = ignore::apply(&root, check).map_err(anyhow::Error::msg)?;
    let what = |add: &str, remove: &str| {
        let mut parts = Vec::new();
        if !u.added.is_empty() {
            parts.push(format!("{add} {}", u.added.join(" ")));
        }
        if !u.removed.is_empty() {
            parts.push(format!("{remove} {}", u.removed.join(" ")));
        }
        parts.join("; ")
    };
    // With --check, whether to exit 0.
    let mut ok = !u.outdated();
    if check && !u.existed {
        println!("missing  {FILE}: `ox gitignore` writes it");
    } else if check && u.outdated() {
        println!(
            "outdated {FILE}: `ox gitignore` would {}",
            what("add", "remove")
        );
    } else if !u.existed {
        println!("wrote    {FILE} ({} patterns)", u.added.len());
    } else if u.outdated() {
        println!("updated  {FILE}: {}", what("added", "removed"));
    } else if !check && u.changed {
        println!("updated  {FILE} (the same patterns, newly worded)");
    } else {
        println!("ok       {FILE} is up to date");
    }
    if let Some(paths) = ignore::tracked(&root).filter(|t| !t.is_empty()) {
        ok = false;
        let quoted: Vec<String> = paths.iter().map(|p| ox_core::mcp::shell_quote(p)).collect();
        let git = if root == std::path::Path::new(".") {
            "git".to_string()
        } else {
            format!(
                "git -C {}",
                ox_core::mcp::shell_quote(&root.to_string_lossy())
            )
        };
        println!(
            "tracked  Git still tracks {} of this machine's files (ignoring a file does not untrack it):",
            paths.len()
        );
        for p in &paths {
            println!("           {p}");
        }
        println!(
            "         To stop tracking them and keep the files, run this, then commit:\n           {git} rm --cached -- {}\n         Other clones lose their copies of them when they pull that commit.",
            quoted.join(" ")
        );
    }
    if check && !ok {
        std::process::exit(1);
    }
    Ok(())
}

#[cfg(feature = "kernels")]
/// `ox test-kernel`: jupyter-zmq-client's test kernel, with the answers Ox's tests expect.
fn test_kernel(connection_file: &std::path::Path) -> Result<()> {
    use jupyter_protocol::{DisplayData, ErrorOutput, JupyterMessageContent, Media, MediaType};
    use jupyter_zmq_client::{CannedResponse, TestKernel, TestKernelConfig};
    let config = TestKernelConfig::new()
        .with_response(
            "1/0",
            CannedResponse {
                outputs: vec![JupyterMessageContent::ErrorOutput(ErrorOutput {
                    ename: "ZeroDivisionError".into(),
                    evalue: "division by zero".into(),
                    traceback: vec![
                        "\u{1b}[0;31mZeroDivisionError\u{1b}[0m: division by zero".into(),
                    ],
                })],
            },
        )
        .with_response(
            "fig",
            CannedResponse {
                outputs: vec![JupyterMessageContent::DisplayData(DisplayData::new(
                    Media::new(vec![
                        MediaType::Other((
                            "application/vnd.plotly.v1+json".into(),
                            serde_json::json!({ "data": [{ "type": "bar", "y": [1, 3] }], "layout": { "height": 300 } }),
                        )),
                        MediaType::Plain("Figure()".into()),
                    ]),
                ))],
            },
        );
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(async {
        let h = TestKernel::start_from_file(connection_file, config).await?;
        let _ = h.await;
        Ok::<(), anyhow::Error>(())
    })
}
