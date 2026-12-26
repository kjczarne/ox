//! Ox desktop app: `ox-desktop [VAULT]` opens VAULT (default: $OX_VAULT, else the vault opened
//! last, else a folder chosen in the window). The app itself is the library (src/lib.rs), which
//! Android runs too.
//!
//! `ox-desktop mcp [--vault VAULT]` is the MCP server on stdio, as `ox mcp` is.
//!
//! `ox-desktop --capture [VAULT]` opens a small window that captures into the vault's inbox and
//! closes: for a keyboard shortcut of the desktop's own (GNOME's custom shortcuts).
//!
//! `ox-desktop --no-extensions [VAULT]` starts without outside plugins.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    // `ox-desktop mcp [--vault PATH | PATH]`: MCP on stdio for Claude Code, no window.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "mcp") {
        let rest = &args[2..];
        let root = match rest.iter().position(|a| a == "--vault" || a == "-v") {
            Some(i) => rest.get(i + 1).map(PathBuf::from),
            None => rest.first().map(PathBuf::from),
        }
        .or_else(|| std::env::var_os("OX_VAULT").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."));
        if let Err(e) = ox_core::mcp::run_stdio(&root) {
            eprintln!("ox mcp: {e}");
            std::process::exit(1);
        }
        return;
    }
    if args.get(1).is_some_and(|a| a == "--version" || a == "-V") {
        println!("ox-desktop {}", ox_core::build_version());
        return;
    }
    let capture = args.iter().skip(1).any(|a| a == "--capture");
    if args.iter().skip(1).any(|a| a == "--no-extensions") {
        ox_app::no_extensions();
    }
    let vault = args
        .iter()
        .skip(1)
        .find(|a| *a != "--capture" && *a != "--no-extensions")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("OX_VAULT").map(PathBuf::from));
    ox_app::run_with(vault, capture);
}
