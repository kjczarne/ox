//! Ox desktop shell: the same UI as `ox serve`, in a native window, with ox-core running
//! in-process. The UI calls one command, `rpc`, which goes to the same dispatcher the WebSocket
//! server uses; core events arrive as `ox-event`.
//!
//! Usage: `ox-desktop [VAULT]` (default: $OX_VAULT, else the current folder).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use ox_core::rpc::{self, RpcError};
use ox_core::{Vault, watch};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

struct OxState {
    vault: Arc<Vault>,
    _watcher: Option<watch::Watcher>,
}

#[tauri::command]
async fn rpc(state: State<'_, OxState>, method: String, params: Value) -> Result<Value, RpcError> {
    let vault = state.vault.clone();
    tauri::async_runtime::spawn_blocking(move || rpc::dispatch(&vault, &method, params))
        .await
        .map_err(|e| RpcError {
            code: "internal".into(),
            message: e.to_string(),
            data: None,
        })?
}

fn vault_path() -> PathBuf {
    std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("OX_VAULT").map(PathBuf::from))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

fn main() {
    let path = vault_path();
    let vault = match Vault::open(&path) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("ox: cannot open vault {}: {e}", path.display());
            std::process::exit(1);
        }
    };
    tauri::Builder::default()
        .setup(move |app| {
            let handle = app.handle().clone();
            vault.subscribe(move |e| {
                let _ = handle.emit("ox-event", e);
            });
            vault.start_search();
            let watcher = match watch::watch(vault.clone()) {
                Ok(w) => Some(w),
                Err(e) => {
                    eprintln!("ox: file watching is off: {e}");
                    None
                }
            };
            if let Some(w) = app.get_webview_window("main") {
                w.set_title(&format!("{} · Ox", vault.name()))?;
            }
            app.manage(OxState {
                vault,
                _watcher: watcher,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![rpc])
        .run(tauri::generate_context!())
        .expect("error while running Ox");
}
