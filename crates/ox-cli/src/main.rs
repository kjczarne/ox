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
#[command(name = "ox", version, args_conflicts_with_subcommands = true)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
    /// Vault folder (default: the current folder)
    vault: Option<PathBuf>,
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
    /// Call one core RPC method and print the JSON result, e.g. `ox rpc note.read '{"path":"a.md"}'`
    Rpc {
        method: String,
        params: Option<String>,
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
    });
    match cmd {
        Cmd::Serve {
            vault,
            port,
            open,
            ui_dir,
            token,
        } => {
            let v = open_vault(vault)?;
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
        Cmd::Rpc {
            method,
            params,
            vault,
        } => {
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
