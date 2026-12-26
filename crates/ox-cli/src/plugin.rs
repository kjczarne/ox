//! `ox plugin`: for people and agents who write plugins (the plugin standard, P22).

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use ox_core::{Vault, extensions};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Subcommand)]
pub enum PluginCmd {
    /// Make a new plugin: a folder with a manifest, a module that works, the types and a README
    New {
        /// The folder to make. Its name is the plugin's ID, such as word-goal
        folder: PathBuf,
    },
    /// Check a plugin's manifest, files and names, and that its module parses
    ///
    /// Prints each problem as `file:line: message` and exits with status 1 if the plugin cannot
    /// run. It never runs the plugin.
    Check {
        folder: PathBuf,
        /// Print the problems as JSON
        #[arg(long)]
        json: bool,
    },
    /// Run Ox with this plugin, reloading it at each change
    ///
    /// The plugin runs with full access while this command does, without being allowed in
    /// Settings, and only in the Ox this starts. Without --vault, that is on a scratch vault with
    /// one note, removed at the end.
    Dev {
        folder: PathBuf,
        #[arg(long, short)]
        vault: Option<PathBuf>,
        #[arg(long, default_value_t = 7710)]
        port: u16,
        /// Open the editor in an app window
        #[arg(long)]
        open: bool,
        /// Access token (default: random)
        #[arg(long, env = "OX_TOKEN")]
        token: Option<String>,
        /// Serve the UI from this folder instead of the built-in copy (for UI development)
        #[arg(long)]
        ui_dir: Option<PathBuf>,
    },
    /// Write the skill that teaches agents to make plugins, as a folder `ox-plugin`
    ///
    /// Give the folder your agent reads skills from, such as .claude/skills.
    Skill {
        folder: PathBuf,
        /// Write over files that differ
        #[arg(long)]
        force: bool,
    },
}

pub fn run(cmd: PluginCmd) -> Result<()> {
    match cmd {
        PluginCmd::New { folder } => new(&folder),
        PluginCmd::Check { folder, json } => check(&folder, json),
        PluginCmd::Dev {
            folder,
            vault,
            port,
            open,
            token,
            ui_dir,
        } => dev(&folder, vault, port, open, token, ui_dir),
        PluginCmd::Skill { folder, force } => skill(&folder, force),
    }
}

fn new(folder: &Path) -> Result<()> {
    let id = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    extensions::check_id(&id).map_err(anyhow::Error::msg)?;
    if folder.exists() {
        bail!("{} exists already", folder.display());
    }
    std::fs::create_dir_all(folder).with_context(|| format!("making {}", folder.display()))?;
    for (name, text) in extensions::template(&id) {
        std::fs::write(folder.join(name), text)?;
        println!("{}", folder.join(name).display());
    }
    println!(
        "\nTry it:  ox plugin dev {0} --open\nCheck it: ox plugin check {0}\nUse it:  copy the folder to {1}/{id} in a vault, and allow it in Settings → Plugins",
        folder.display(),
        extensions::DIR
    );
    Ok(())
}

/// Whether the module parses, by Node when there is one. It is not run.
fn parses(folder: &Path) -> Result<Option<extensions::Problem>, String> {
    let code = std::fs::read(folder.join(extensions::MODULE)).map_err(|e| e.to_string())?;
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    // As .mjs: Node takes a .js file for a module only with a package.json that says so.
    let file = dir.path().join("main.mjs");
    std::fs::write(&file, code).map_err(|e| e.to_string())?;
    let out = Command::new("node")
        .arg("--check")
        .arg(&file)
        .output()
        .map_err(|_| "Node is not installed".to_string())?;
    if out.status.success() {
        return Ok(None);
    }
    // main.mjs:3, the line, a caret, and `SyntaxError: …`.
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let line = err
        .lines()
        .find_map(|l| l.split_once("main.mjs:")?.1.trim().parse().ok());
    let message = err
        .lines()
        .find(|l| l.contains("Error:"))
        .unwrap_or("does not parse")
        .to_string();
    Ok(Some(extensions::Problem {
        file: extensions::MODULE.into(),
        line,
        message,
        warning: false,
    }))
}

fn check(folder: &Path, json: bool) -> Result<()> {
    let folder = real(folder)?;
    let plugin = extensions::read(&folder, true);
    let mut problems = plugin.problems;
    let mut unchecked = None;
    if !plugin.code.is_empty() {
        match parses(&folder) {
            Ok(p) => problems.extend(p),
            Err(why) => unchecked = Some(why),
        }
    }
    let broken = problems.iter().any(|p| !p.warning);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "ok": !broken,
                "problems": problems,
                "syntax_checked": unchecked.is_none(),
            }))?
        );
    } else {
        for p in &problems {
            println!(
                "{}{}: {}{}",
                p.file,
                p.line.map(|l| format!(":{l}")).unwrap_or_default(),
                if p.warning { "warning: " } else { "" },
                p.message
            );
        }
        if let Some(why) = &unchecked {
            println!("main.js: not checked for syntax errors: {why}");
        }
        if !broken {
            println!(
                "{} {}: no errors. This does not run the plugin: try it with ox plugin dev",
                plugin.id,
                plugin.manifest["version"].as_str().unwrap_or("")
            );
        }
    }
    if broken {
        std::process::exit(1);
    }
    Ok(())
}

fn real(folder: &Path) -> Result<PathBuf> {
    let f = std::fs::canonicalize(folder).with_context(|| folder.display().to_string())?;
    if !f.is_dir() {
        bail!("{} is not a folder", folder.display());
    }
    Ok(f)
}

fn dev(
    folder: &Path,
    vault: Option<PathBuf>,
    port: u16,
    open: bool,
    token: Option<String>,
    ui_dir: Option<PathBuf>,
) -> Result<()> {
    let folder = real(folder)?;
    let plugin = extensions::read(&folder, false);
    for p in &plugin.problems {
        let line = p.line.map(|l| format!(":{l}")).unwrap_or_default();
        eprintln!("ox: {}{line}: {}", p.file, p.message);
    }
    // Kept until the end of this function, when Ox has stopped.
    let scratch = match vault {
        Some(_) => None,
        None => Some(tempfile::Builder::new().prefix("ox-plugin-").tempdir()?),
    };
    let root = match (&vault, &scratch) {
        (Some(v), _) => v.clone(),
        (None, Some(d)) => {
            let blocks: String = plugin.manifest["contributes"]["renderers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|l| l.as_str())
                .map(|l| format!("\n```{l}\n```\n"))
                .collect();
            std::fs::write(
                d.path().join("Try it.md"),
                format!(
                    "# Try it\n\nA scratch vault: it goes when `ox plugin dev` stops.\n{blocks}\n- [ ] A task\n"
                ),
            )?;
            d.path().to_path_buf()
        }
        _ => unreachable!(),
    };
    let v = Vault::open(&root).with_context(|| format!("opening vault {}", root.display()))?;
    v.extensions.develop(folder.clone());
    eprintln!(
        "ox: running the plugin in {} with full access to {}",
        folder.display(),
        root.display()
    );
    let watched = v.clone();
    std::thread::spawn(move || {
        let mut last = extensions::read(&folder, false).hash;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(400));
            let now = extensions::read(&folder, false);
            if now.hash == last {
                continue;
            }
            last = now.hash;
            for p in &now.problems {
                let line = p.line.map(|l| format!(":{l}")).unwrap_or_default();
                eprintln!("ox: {}{line}: {}", p.file, p.message);
            }
            eprintln!("ox: the plugin changed");
            watched.extensions_changed();
        }
    });
    let rt = tokio::runtime::Runtime::new()?;
    rt.block_on(crate::serve::serve(v, port, token, ui_dir, open))
}

fn skill(folder: &Path, force: bool) -> Result<()> {
    let dir = folder.join("ox-plugin");
    let files = extensions::SKILL.map(|(name, text)| (dir.join(name), text));
    if !force {
        for (path, text) in &files {
            if std::fs::read_to_string(path).is_ok_and(|t| t != *text) {
                bail!(
                    "{} differs from this version's: use --force to write over it",
                    path.display()
                );
            }
        }
    }
    for (path, text) in &files {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        std::fs::write(path, text)?;
        println!("{}", path.display());
    }
    Ok(())
}
