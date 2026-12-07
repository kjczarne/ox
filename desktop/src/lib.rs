//! The Ox app shell (Tauri 2), on the desktop and on Android: the same UI as `ox serve`, with
//! ox-core running in-process. The UI calls one command, `rpc`, which goes to the same dispatcher
//! the WebSocket server uses; core events arrive as `ox-event`.
//!
//! Before a vault is open (on Android, until one is chosen), `rpc` answers the shell's own
//! methods, `app.*`: what platform this is and which vault is open, the folders to choose one
//! from, opening a vault, and (on Android) All files access, which reading a vault in shared
//! storage needs. The chosen vault is remembered in the app's own config folder.

use ox_core::rpc::{self, RpcError};
use ox_core::{Vault, watch};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, Runtime, State};

/// A vault the app has open, with what runs beside it.
struct Opened {
    vault: Arc<Vault>,
    _watcher: Option<watch::Watcher>,
    #[cfg(desktop)]
    _mcp: Option<ox_core::instance::Registration>,
}

#[derive(Default)]
struct OxState {
    opened: Mutex<Option<Opened>>,
    /// Why the remembered vault could not be opened at start, for the chooser to say.
    error: Mutex<Option<String>>,
}

impl OxState {
    fn vault(&self) -> Option<Arc<Vault>> {
        self.opened
            .lock()
            .unwrap()
            .as_ref()
            .map(|o| o.vault.clone())
    }
}

/// What the app remembers between runs, in its own config folder (not in the vault).
#[derive(Serialize, Deserialize, Default)]
struct AppSettings {
    vault: Option<PathBuf>,
}

fn settings_file<R: Runtime>(app: &AppHandle<R>) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("app.json"))
}

fn load_settings<R: Runtime>(app: &AppHandle<R>) -> AppSettings {
    settings_file(app)
        .and_then(|f| std::fs::read_to_string(f).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_settings<R: Runtime>(app: &AppHandle<R>, s: &AppSettings) {
    if let Some(f) = settings_file(app) {
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(f, serde_json::to_string_pretty(s).unwrap_or_default());
    }
}

fn err(code: &str, message: impl Into<String>) -> RpcError {
    RpcError {
        code: code.into(),
        message: message.into(),
        data: None,
    }
}

/// Open `path` as the vault: index it, send its events to the window, watch it.
fn open_vault<R: Runtime>(app: &AppHandle<R>, state: &OxState, path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    let vault = Vault::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    // A phone keeps its own editor settings and layout, outside the vault.
    #[cfg(mobile)]
    if let Some(dir) = device_dir(app, path) {
        let file = ox_core::config::device_file(&dir);
        if !file.exists() {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(
                &file,
                "# This device's own editor and appearance settings, over the vault's.\n\
                 [editor]\nvim = false\n",
            );
        }
        vault.set_device_dir(Some(dir));
    }
    let handle = app.clone();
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
    #[cfg(desktop)]
    let mcp = match ox_core::mcp::start(vault.clone()) {
        Ok((url, reg)) => {
            vault.set_mcp_url(Some(url));
            Some(reg)
        }
        Err(e) => {
            eprintln!("ox: the MCP server is off: {e}");
            None
        }
    };
    // The window answers the editor requests agents make (active note, selection).
    vault.ui_window(1);
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_title(&format!("{} · Ox", vault.name()));
    }
    *state.opened.lock().unwrap() = Some(Opened {
        vault,
        _watcher: watcher,
        #[cfg(desktop)]
        _mcp: mcp,
    });
    *state.error.lock().unwrap() = None;
    Ok(())
}

/// This device's folder for a vault's settings and layout, in the app's private storage: one per
/// vault, named after its folder.
#[cfg(mobile)]
fn device_dir<R: Runtime>(app: &AppHandle<R>, vault: &Path) -> Option<PathBuf> {
    let name: String = vault
        .file_name()?
        .to_string_lossy()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    Some(app.path().app_data_dir().ok()?.join("vaults").join(name))
}

/// Where to start choosing a vault: shared storage on Android, the home folder elsewhere.
fn start_folder() -> PathBuf {
    if cfg!(target_os = "android") {
        return PathBuf::from("/storage/emulated/0");
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// A folder's subfolders, for choosing a vault. Hidden folders are left out.
fn list_dirs(path: &Path) -> Result<Value, String> {
    let rd = std::fs::read_dir(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut dirs: Vec<String> = rd
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    dirs.sort_by_key(|n| n.to_lowercase());
    let vault_like = path.join(".obsidian").is_dir() || path.join(".ox").is_dir();
    Ok(json!({
        "path": path, "parent": path.parent(), "dirs": dirs, "vault_like": vault_like,
    }))
}

#[derive(Deserialize)]
struct PathP {
    path: Option<PathBuf>,
}

/// The shell's own methods (`app.*`).
fn app_call<R: Runtime>(
    app: &AppHandle<R>,
    state: &OxState,
    method: &str,
    params: Value,
) -> Result<Value, RpcError> {
    let path = || -> Option<PathBuf> {
        serde_json::from_value::<PathP>(params.clone())
            .ok()
            .and_then(|p| p.path)
    };
    match method {
        "status" => {
            let v = state.vault();
            Ok(json!({
                "platform": std::env::consts::OS,
                "mobile": cfg!(mobile),
                "vault": v.as_ref().map(|v| v.root().to_path_buf()),
                "remembered": load_settings(app).vault,
                "start": start_folder(),
                "storage": storage_access(app),
                "error": *state.error.lock().unwrap(),
            }))
        }
        "dirs" => list_dirs(&path().unwrap_or_else(start_folder)).map_err(|e| err("io", e)),
        "open" => {
            let p = path().ok_or_else(|| err("invalid", "give the vault's path"))?;
            open_vault(app, state, &p).map_err(|e| err("io", e))?;
            save_settings(app, &AppSettings { vault: Some(p) });
            app_call(app, state, "status", Value::Null)
        }
        "request_storage" => {
            request_storage_access(app);
            Ok(json!({ "ok": true }))
        }
        _ => Err(err("not_found", format!("no method app.{method}"))),
    }
}

#[tauri::command]
async fn rpc(
    app: AppHandle,
    state: State<'_, OxState>,
    method: String,
    params: Value,
) -> Result<Value, RpcError> {
    if let Some(m) = method.strip_prefix("app.") {
        return app_call(&app, &state, m, params);
    }
    let vault = state
        .vault()
        .ok_or_else(|| err("no_vault", "no vault is open"))?;
    tauri::async_runtime::spawn_blocking(move || rpc::dispatch(&vault, &method, params))
        .await
        .map_err(|e| err("internal", e.to_string()))?
}

// ---------------------------------------------------------------------------------------------
// All files access (Android): asked of Android through a small plugin in the app's own code
// (gen/android/app/src/main/java/local/ox/editor/StoragePlugin.kt).

#[cfg(target_os = "android")]
struct Storage<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
fn storage_plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("oxstorage")
        .setup(|app, api| {
            let handle = api.register_android_plugin("local.ox.editor", "StoragePlugin")?;
            app.manage(Storage(handle));
            Ok(())
        })
        .build()
}

/// Whether Ox may read and write shared storage.
#[cfg(target_os = "android")]
fn storage_access<R: Runtime>(app: &AppHandle<R>) -> bool {
    #[derive(Deserialize)]
    struct Granted {
        granted: bool,
    }
    app.try_state::<Storage<R>>()
        .and_then(|s| s.0.run_mobile_plugin::<Granted>("status", ()).ok())
        .is_some_and(|g| g.granted)
}

/// Off Android, the vault is an ordinary folder: always.
#[cfg(not(target_os = "android"))]
fn storage_access<R: Runtime>(_app: &AppHandle<R>) -> bool {
    true
}

/// Open Android's settings page where All files access is granted to Ox.
fn request_storage_access<R: Runtime>(app: &AppHandle<R>) {
    #[cfg(target_os = "android")]
    if let Some(s) = app.try_state::<Storage<R>>() {
        let _ = s.0.run_mobile_plugin::<Value>("request", ());
    }
    let _ = app;
}

// ---------------------------------------------------------------------------------------------

/// Links that leave Ox for the system's app for them: web pages, mail and Zotero items (what
/// the vault's notes link to). Nothing else is handed on, `file:` above all, so clicking a
/// link in a note cannot start a program.
fn opens_outside(url: &tauri::Url) -> bool {
    matches!(url.scheme(), "http" | "https" | "mailto" | "zotero")
}

/// Open a link the page asked to open in a new window (`target="_blank"`, `window.open`),
/// which the webview would otherwise drop, in the system's browser, mail client or Zotero.
#[cfg(desktop)]
fn open_outside(url: &tauri::Url) {
    if !opens_outside(url) {
        eprintln!("ox: not opening {url}: only web, mail and Zotero links open outside Ox");
        return;
    }
    if let Err(e) = open::that_detached(url.as_str()) {
        eprintln!("ox: cannot open {url}: {e}");
    }
}

/// On Android, a link that leaves Ox: the app for it (the browser, mail), through an intent.
#[cfg(target_os = "android")]
fn open_outside<R: Runtime>(app: &AppHandle<R>, url: &tauri::Url) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let url = url.to_string();
    let _ = window.with_webview(move |webview| {
        webview.jni_handle().exec(move |env, activity, _| {
            if let Err(e) = view_intent(env, activity, &url) {
                // No app for it (a Zotero link on a phone): Java threw, and Ox carries on.
                let _ = env.exception_clear();
                eprintln!("ox: cannot open {url}: {e}");
            }
        })
    });
}

/// `startActivity(new Intent(Intent.ACTION_VIEW, Uri.parse(url)))`.
#[cfg(target_os = "android")]
fn view_intent(
    env: &mut jni::JNIEnv,
    activity: &jni::objects::JObject,
    url: &str,
) -> jni::errors::Result<()> {
    let text = env.new_string(url)?;
    let uri = env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[(&text).into()],
        )?
        .l()?;
    let action = env.new_string("android.intent.action.VIEW")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;Landroid/net/Uri;)V",
        &[(&action).into(), (&uri).into()],
    )?;
    env.call_method(
        activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[(&intent).into()],
    )?;
    Ok(())
}

/// Whether a page the webview is about to load is Ox's own: the app, or a frame's `about:`,
/// `blob:` or `data:` document (and the dev server, in development).
#[cfg(target_os = "android")]
fn in_app(url: &tauri::Url, dev: Option<&tauri::Url>) -> bool {
    matches!(url.scheme(), "about" | "blob" | "data")
        || url.host_str() == Some("tauri.localhost")
        || dev.is_some_and(|d| d.host_str() == url.host_str() && d.port() == url.port())
}

/// Run the app. `vault`: the vault to open at once (the desktop's command line); without one,
/// the vault opened last, if it can still be opened, else the UI asks for one.
pub fn run_with(vault: Option<PathBuf>) {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(storage_plugin());
    builder
        .manage(OxState::default())
        // The Reminders plugin shows reminders with the web's Notification API, for which
        // WebKitGTK asks the app: yes, as the page is Ox's own. (Android's webview has no web
        // notifications; there reminders show inside Ox.)
        .on_permission_request(|_, kind| match kind {
            tauri::webview::PermissionKind::Notifications => {
                tauri::webview::PermissionResponse::Allow
            }
            _ => tauri::webview::PermissionResponse::Default,
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let state = app.state::<OxState>();
            let path = vault.or_else(|| load_settings(&handle).vault);
            if let Some(p) = path {
                let r = if storage_access(&handle) {
                    open_vault(&handle, &state, &p)
                } else {
                    Err("Ox may not read shared storage yet".into())
                };
                if let Err(e) = r {
                    eprintln!("ox: {e}");
                    *state.error.lock().unwrap() = Some(e);
                }
            }
            // The window from tauri.conf.json (`create: false`), built here to hand links on.
            let config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("no window in tauri.conf.json")?;
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            #[cfg(desktop)]
            let window = window.on_new_window(|url, _| {
                open_outside(&url);
                tauri::webview::NewWindowResponse::Deny
            });
            // Android's webview has no new windows: such a link loads in Ox's own page, which it
            // would replace. One that leaves Ox goes to its app instead, and Ox stays.
            #[cfg(target_os = "android")]
            let window = {
                let handle = app.handle().clone();
                let dev = app
                    .config()
                    .build
                    .dev_url
                    .clone()
                    .filter(|_| tauri::is_dev());
                window.on_navigation(move |url| {
                    if in_app(url, dev.as_ref()) {
                        return true;
                    }
                    if opens_outside(url) {
                        open_outside(&handle, url);
                    }
                    false
                })
            };
            window.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![rpc])
        .run(tauri::generate_context!())
        .expect("error while running Ox");
}

/// The app's entry point on Android (and iOS).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with(None);
}

#[cfg(test)]
mod tests {
    use super::opens_outside;

    #[test]
    fn web_mail_and_zotero_links_leave_ox_and_nothing_else() {
        let opens = |u: &str| opens_outside(&u.parse().unwrap());
        assert!(opens("https://example.org/page?q=1#top"));
        assert!(opens("http://127.0.0.1:8384/"));
        assert!(opens("mailto:someone@example.org"));
        assert!(opens("zotero://select/library/items/ABCD1234"));
        for u in [
            "file:///etc/hostname",
            "javascript:alert(1)",
            "data:text/html,x",
            "smb://host/share",
            "vscode-webview://x",
        ] {
            assert!(!opens(u), "{u}");
        }
    }
}
