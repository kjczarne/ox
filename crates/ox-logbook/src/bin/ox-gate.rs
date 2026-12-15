//! `ox-gate`: the Logbook's checks alone, for Git hooks and CI (OX-159, OX-163). The same
//! rules and output as `ox`, built from `ox-logbook` with nothing else of Ox.

use ox_logbook::Logbook;
use ox_logbook::gate;
use ox_logbook::hooks;
use ox_logbook::record::{self, Parsed};
use ox_logbook::rules::{self, Problem};
use ox_logbook::source::{self, Dir};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "\
ox-gate: the Logbook's checks, for Git hooks and CI

Usage:
  ox-gate validate [DIR] [--range OLD..NEW] [--json]
      Check every logbook in DIR (default: the current folder), or every commit in a range
      of DIR's Git repository against its parents, then the range's last tree.
  ox-gate fmt [--check] [PATH...]
      Rewrite records into canonical form (sealed entries are never rewritten). With
      --check, list the records that are not, and change nothing.
  ox-gate verify [DIR] [--json]
      Every rule; every blob the records name, in the store and hashing to its name, and
      every result table valid; every timestamp token, covering its entry and signed by an
      authority the logbook keeps a certificate of (with the `openssl` program); and, when
      DIR is in a Git repository, its whole history: each commit against its parents, and
      each commit to a logbook signed, with a signature that verifies. Offline.
  ox-gate hook install [DIR]
      Put the pre-commit and pre-push hooks in DIR's Git repository (default: the current
      folder's). A hook already there that is not the gate's is kept, and nothing is written.
  ox-gate hook pre-commit | pre-push | pre-receive
      What the hooks run, as Git calls them: the gate over what is staged, over the commits
      a push sends, or on a server over the commits it receives.

Exit status: 0 without errors (warnings are printed), 1 with errors, 2 for a usage error.";

struct Args {
    cmd: String,
    paths: Vec<PathBuf>,
    range: Option<String>,
    json: bool,
    check: bool,
}

fn parse(mut it: impl Iterator<Item = String>) -> Result<Args, String> {
    let cmd = it.next().ok_or("no command")?;
    let mut a = Args {
        cmd,
        paths: Vec::new(),
        range: None,
        json: false,
        check: false,
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--json" => a.json = true,
            "--check" => a.check = true,
            "--range" => a.range = Some(it.next().ok_or("--range needs OLD..NEW")?),
            s if s.starts_with("--range=") => a.range = Some(s["--range=".len()..].to_string()),
            s if s.starts_with('-') => return Err(format!("unknown option {s}")),
            s => a.paths.push(PathBuf::from(s)),
        }
    }
    Ok(a)
}

/// Print problems as `ox` does, and say how it went.
fn report(problems: &[Problem], json: bool, what: &str) -> ExitCode {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&rules::to_json(problems)).unwrap_or_default()
        );
    } else {
        for p in problems {
            println!("{p}");
        }
        eprintln!("{what}: {}", rules::summary(problems));
    }
    if problems.iter().any(Problem::is_error) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn one_dir(paths: &[PathBuf]) -> Result<PathBuf, String> {
    match paths {
        [] => Ok(PathBuf::from(".")),
        [one] => Ok(one.clone()),
        _ => Err("give one folder".into()),
    }
}

/// The records to format: every record file of every logbook in a folder, or the files given,
/// each with its logbook.
fn records_in(path: &Path) -> Result<Vec<(Logbook, PathBuf, String)>, String> {
    if path.is_dir() {
        let mut out = Vec::new();
        for l in source::load(&Dir(path.to_path_buf()))? {
            let root = path.join(l.prefix.trim_end_matches('/'));
            let rels: Vec<String> = l
                .tree
                .records
                .iter()
                .map(|r| r.path.clone())
                .chain(l.tree.broken.iter().map(|b| b.path.clone()))
                .collect();
            let lb = Logbook::open(&root)?;
            for rel in rels {
                out.push((lb.clone(), root.join(&rel), rel));
            }
        }
        return Ok(out);
    }
    let abs = std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let root = Logbook::find_root(&abs, Path::new("/"))
        .ok_or_else(|| format!("{} is not in a logbook", path.display()))?;
    let rel = abs
        .strip_prefix(&root)
        .map_err(|e| e.to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    Ok(vec![(Logbook::open(&root)?, path.to_path_buf(), rel)])
}

fn fmt(paths: &[PathBuf], check: bool) -> Result<ExitCode, String> {
    let paths = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.to_vec()
    };
    let (mut changed, mut failed) = (0, 0);
    for p in &paths {
        for (lb, file, rel) in records_in(p)? {
            let text =
                std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
            if let Parsed::Record(r) = record::parse(&rel, &text)
                && r.is_sealed()
            {
                continue;
            }
            match gate::format(&lb, &rel, &text) {
                Ok(t) if t == text => {}
                Ok(t) => {
                    changed += 1;
                    if check {
                        println!("{}: not in canonical form", file.display());
                    } else {
                        std::fs::write(&file, t).map_err(|e| format!("{}: {e}", file.display()))?;
                        println!("formatted {}", file.display());
                    }
                }
                Err(mut problem) => {
                    failed += 1;
                    problem.path = file.display().to_string();
                    println!("{problem}");
                }
            }
        }
    }
    let would = if check { "to format" } else { "formatted" };
    eprintln!("{changed} {would}, {failed} that can't be read");
    Ok(if failed > 0 || (check && changed > 0) {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    })
}

fn run(a: Args) -> Result<ExitCode, String> {
    match a.cmd.as_str() {
        "validate" => {
            let dir = one_dir(&a.paths)?;
            let problems = match &a.range {
                Some(r) => source::check_range(&dir, r)?,
                None => source::check(&Dir(dir))?,
            };
            Ok(report(&problems, a.json, "validate"))
        }
        "verify" => {
            let dir = one_dir(&a.paths)?;
            let (problems, history) = source::verify_dir(&dir)?;
            if !history && !a.json {
                eprintln!("verify: not in a Git repository: its history is not checked");
            }
            Ok(report(&problems, a.json, "verify"))
        }
        "fmt" => fmt(&a.paths, a.check),
        "help" | "--help" | "-h" => {
            println!("{USAGE}");
            Ok(ExitCode::SUCCESS)
        }
        "--version" | "-V" => {
            println!("ox-gate {}", env!("CARGO_PKG_VERSION"));
            Ok(ExitCode::SUCCESS)
        }
        other => Err(format!("unknown command {other}")),
    }
}

/// `ox-gate hook …`: Git's arguments are passed as they are, not read as options.
fn hook(args: &[String]) -> ExitCode {
    let Some(name) = args.first() else {
        eprintln!("ox-gate: hook needs install, pre-commit, pre-push or pre-receive\n\n{USAGE}");
        return ExitCode::from(2);
    };
    if name == "install" {
        let dir = args
            .get(1)
            .map_or_else(|| PathBuf::from("."), PathBuf::from);
        return match hooks::install(&dir, "ox-gate") {
            Ok(put) => {
                for p in put {
                    println!("wrote {}", p.display());
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("ox-gate: {e}");
                ExitCode::from(1)
            }
        };
    }
    let mut input = String::new();
    if name != "pre-commit" {
        use std::io::Read;
        let _ = std::io::stdin().read_to_string(&mut input);
    }
    match hooks::run(name, Path::new("."), &args[1..], &input) {
        Ok(problems) => {
            // Git shows a hook's output (a server's, after `remote: `).
            let (lines, last) = hooks::report(name, &problems);
            for l in lines {
                eprintln!("{l}");
            }
            if !problems.is_empty() {
                eprintln!("{last}");
            }
            if problems.iter().any(Problem::is_error) {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("ox-gate: {e}");
            ExitCode::from(2)
        }
    }
}

fn main() -> ExitCode {
    let all: Vec<String> = std::env::args().skip(1).collect();
    if all.first().is_some_and(|a| a == "hook") {
        return hook(&all[1..]);
    }
    let args = match parse(all.into_iter()) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("ox-gate: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    run(args).unwrap_or_else(|e| {
        eprintln!("ox-gate: {e}");
        ExitCode::from(2)
    })
}
