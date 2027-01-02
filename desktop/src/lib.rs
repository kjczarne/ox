//! The Ox app shell (Tauri 2), on the desktop and on Android: the same UI as `ox serve`, with
//! ox-core running in-process. The UI calls one command, `rpc`, which goes to the same dispatcher
//! the WebSocket server uses; core events arrive as `ox-event`.
//!
//! Before a vault is open (on Android, until one is chosen), `rpc` answers the shell's own
//! methods, `app.*`: what platform this is and which vault is open, the folders to choose one
//! from, opening a vault, and (on Android) All files access, which reading a vault in shared
//! storage needs. The chosen vault is remembered in the app's own config folder. The welcome
//! screen's Git and Syncthing dialogs call the core's `setup.*`, which needs no vault either.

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
    /// The capture window's vault (`ox-desktop --capture`): captured into without opening it.
    capture: Mutex<Option<PathBuf>>,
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

static NO_EXTENSIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Open vaults without their outside plugins (`ox-desktop --no-extensions`).
pub fn no_extensions() {
    NO_EXTENSIONS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Open `path` as the vault: index it, send its events to the window, watch it.
fn open_vault<R: Runtime>(app: &AppHandle<R>, state: &OxState, path: &Path) -> Result<(), String> {
    if !path.is_dir() {
        return Err(format!("{} is not a folder", path.display()));
    }
    let vault = Vault::open(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    if NO_EXTENSIONS.load(std::sync::atomic::Ordering::Relaxed) {
        vault.extensions.turn_off();
    }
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
    vault.start_background();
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
    let vault_like = ox_core::setup::vault_like(path);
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
        // The capture window closes the app once it has captured.
        "close" => {
            app.exit(0);
            Ok(json!({}))
        }
        // What other apps shared into Ox, the launcher's capture shortcut, and the review's
        // notification (Android; elsewhere, nothing).
        "pending_capture" => pending_capture(app),
        "schedule_review" => schedule_review(app, params),
        "schedule_cards" => cards_plugin(app, "scheduleCards", params, json!({})),
        "pending_cards" => cards_plugin(app, "pendingCards", json!({}), json!({ "cards": false })),
        "paste_files" => paste_files(app, state, params),
        "copied_file" => first_copied(&copied_files(app)?, COPIED_LIMIT).map_err(|e| err("io", e)),
        _ => Err(err("not_found", format!("no method app.{method}"))),
    }
}

/// The largest copied file the capture box takes from the clipboard (it goes to the page whole).
const COPIED_LIMIT: u64 = 64 << 20;

/// The first file of `files` (the clipboard's), for the capture box, which keeps a file to
/// capture with the text: its name and its bytes in base64, or null if none is a file. Without a
/// vault, as the capture window has none.
fn first_copied(files: &[PathBuf], limit: u64) -> Result<Value, String> {
    use base64::Engine;
    let Some(f) = files.iter().find(|f| f.is_file()) else {
        return Ok(Value::Null);
    };
    let name = f
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let size = f.metadata().map_err(|e| format!("{name}: {e}"))?.len();
    if size > limit {
        return Err(format!(
            "{name} is {} MB; a copied file can be up to {} MB",
            size >> 20,
            limit >> 20
        ));
    }
    let bytes = std::fs::read(f).map_err(|e| format!("{name}: {e}"))?;
    Ok(json!({
        "name": name,
        "data": base64::engine::general_purpose::STANDARD.encode(bytes),
    }))
}

#[derive(Deserialize)]
struct NoteP {
    note: String,
}

/// Paste the image files on the clipboard into note `note`. A file manager copies where a file
/// is, not the picture, and WebKitGTK keeps that from the page (the paste event has no files and
/// no text), so the editor asks the app, which reads the clipboard itself. The paths come from
/// the clipboard, never from the page.
fn paste_files<R: Runtime>(
    app: &AppHandle<R>,
    state: &OxState,
    params: Value,
) -> Result<Value, RpcError> {
    let NoteP { note } =
        serde_json::from_value(params).map_err(|e| err("invalid", e.to_string()))?;
    let vault = state
        .vault()
        .ok_or_else(|| err("no_vault", "no vault is open"))?;
    let files = copied_files(app)?;
    Ok(json!(vault.attach_copies(&note, &files)?))
}

/// The files on the desktop's clipboard (`text/uri-list`), read with GTK on its own thread. The
/// window has the focus that Wayland asks for, as the user is pasting into it.
#[cfg(target_os = "linux")]
fn copied_files<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<PathBuf>, RpcError> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let clipboard = gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD);
        let files: Vec<PathBuf> = clipboard
            .wait_for_uris()
            .iter()
            .filter_map(|uri| gtk::glib::filename_from_uri(uri).ok().map(|(p, _)| p))
            .collect();
        let _ = tx.send(files);
    })
    .map_err(|e| err("internal", e.to_string()))?;
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .map_err(|_| err("timeout", "the clipboard did not answer"))
}

/// Elsewhere the webview hands a page the files it pastes.
#[cfg(not(target_os = "linux"))]
fn copied_files<R: Runtime>(_app: &AppHandle<R>) -> Result<Vec<PathBuf>, RpcError> {
    Ok(Vec::new())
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
    if let Some(m) = method.strip_prefix("setup.").map(str::to_string) {
        return tauri::async_runtime::spawn_blocking(move || ox_core::setup::dispatch(&m, params))
            .await
            .map_err(|e| err("internal", e.to_string()))?;
    }
    let capture = state.capture.lock().unwrap().clone();
    if let Some(root) = capture {
        return rpc::capture_only(&root, &method, params);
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
// Sharing into Ox, the launcher's capture shortcut and the review's notification (Android):
// gen/android/app/src/main/java/local/ox/editor/CapturePlugin.kt.

#[cfg(target_os = "android")]
struct Capture<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
fn capture_plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("oxcapture")
        .setup(|app, api| {
            let handle = api.register_android_plugin("local.ox.editor", "CapturePlugin")?;
            app.manage(Capture(handle));
            Ok(())
        })
        .build()
}

/// What was shared into Ox since the UI last asked, and whether the capture shortcut or the
/// review's notification opened it.
fn pending_capture<R: Runtime>(app: &AppHandle<R>) -> Result<Value, RpcError> {
    #[cfg(target_os = "android")]
    if let Some(c) = app.try_state::<Capture<R>>() {
        return c
            .0
            .run_mobile_plugin::<Value>("pending", ())
            .map_err(|e| err("internal", e.to_string()));
    }
    let _ = app;
    Ok(json!({ "shared": [], "open": false, "review": false }))
}

/// The flashcards' daily notifications, and whether one opened Ox (Android; `elsewhere`, that).
fn cards_plugin<R: Runtime>(
    app: &AppHandle<R>,
    command: &str,
    params: Value,
    elsewhere: Value,
) -> Result<Value, RpcError> {
    #[cfg(target_os = "android")]
    if let Some(c) = app.try_state::<Capture<R>>() {
        return c
            .0
            .run_mobile_plugin::<Value>(command, params)
            .map_err(|e| err("internal", e.to_string()));
    }
    let _ = (app, command, params);
    Ok(elsewhere)
}

/// The system's notification that a review is due, at `at` (ms since 1970; null: none).
fn schedule_review<R: Runtime>(app: &AppHandle<R>, params: Value) -> Result<Value, RpcError> {
    #[cfg(target_os = "android")]
    if let Some(c) = app.try_state::<Capture<R>>() {
        return c
            .0
            .run_mobile_plugin::<Value>("schedule", params)
            .map_err(|e| err("internal", e.to_string()));
    }
    let _ = (app, params);
    Ok(json!({}))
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
/// the vault opened last, if it can still be opened, else the UI asks for one. `capture`: only
/// the capture window, for that vault, which is not opened (`ox-desktop --capture`).
pub fn run_with(vault: Option<PathBuf>, capture: bool) {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(storage_plugin()).plugin(capture_plugin());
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
            // The phone's SSH key for Git, in the app's private storage (not backed up).
            #[cfg(mobile)]
            if let Ok(dir) = app.path().app_data_dir() {
                ox_core::git::set_ssh_dir(dir.join("ssh"));
            }
            let path = vault.or_else(|| load_settings(&handle).vault);
            #[cfg(desktop)]
            if capture {
                let Some(root) = path.filter(|p| p.is_dir()) else {
                    eprintln!("ox: which vault? ox-desktop --capture VAULT");
                    std::process::exit(2);
                };
                *state.capture.lock().unwrap() = Some(root.clone());
                let name = root
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                tauri::WebviewWindowBuilder::new(
                    app.handle(),
                    "main",
                    tauri::WebviewUrl::App("index.html?capture".into()),
                )
                .title(format!("Capture into {name} · Ox"))
                .inner_size(560.0, 250.0)
                .min_inner_size(360.0, 180.0)
                .always_on_top(true)
                .center()
                .focused(true)
                .build()?;
                return Ok(());
            }
            let _ = capture;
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
    run_with(None, false);
}

#[cfg(test)]
mod tests {
    use super::{first_copied, opens_outside};

    #[test]
    fn the_capture_box_takes_the_first_copied_file() {
        let dir = std::env::temp_dir().join(format!("ox-copied-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("Pictures")).unwrap();
        std::fs::write(dir.join("cat.png"), b"\x89PNG").unwrap();
        std::fs::write(dir.join("notes.pdf"), b"%PDF").unwrap();
        // A folder is passed over; the first file is taken, whatever it is.
        let files = [
            dir.join("Pictures"),
            dir.join("notes.pdf"),
            dir.join("cat.png"),
        ];
        let v = first_copied(&files, 1 << 20).unwrap();
        assert_eq!(v["name"], "notes.pdf");
        assert_eq!(v["data"], "JVBERg==");
        assert!(first_copied(&files[2..], 1 << 20).unwrap()["data"] == "iVBORw==");
        // Nothing to take, and too big a file.
        assert!(
            first_copied(&[dir.join("Pictures"), dir.join("gone.png")], 1 << 20)
                .unwrap()
                .is_null()
        );
        let big = first_copied(&files[1..], 3).unwrap_err();
        assert!(
            big.starts_with("notes.pdf is ") && big.contains("can be up to"),
            "{big}"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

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
