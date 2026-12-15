//! `ox serve`: the core over a localhost WebSocket, plus the editor UI as static files.
//!
//! Protocol (JSON text frames):
//!   client → server  {"id": 1, "method": "note.read", "params": {"path": "a.md"}}
//!   server → client  {"id": 1, "result": …} | {"id": 1, "error": {"code", "message", "data"}}
//!   server → client  {"event": {"type": "file", …}}

use anyhow::Result;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use ox_core::{Vault, rpc};
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc};

#[derive(RustEmbed)]
#[folder = "../../ui/dist/"]
#[allow_missing = true]
struct Assets;

#[derive(Clone)]
struct AppState {
    vault: Arc<Vault>,
    events: broadcast::Sender<String>,
    token: Arc<String>,
    ui_dir: Option<Arc<PathBuf>>,
}

fn random_token() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("random token");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Open the URL in a Chromium-family app window if one is installed, else the default browser.
fn open_app_window(url: &str) {
    for browser in [
        "google-chrome",
        "google-chrome-stable",
        "chromium",
        "chromium-browser",
        "microsoft-edge",
        "brave-browser",
    ] {
        let ok = std::process::Command::new(browser)
            .arg(format!("--app={url}"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok();
        if ok {
            return;
        }
    }
    let _ = open::that_detached(url);
}

pub async fn serve(
    vault: Arc<Vault>,
    port: u16,
    token: Option<String>,
    ui_dir: Option<PathBuf>,
    open: bool,
) -> Result<()> {
    let kernels_vault = vault.clone();
    let (tx, _) = broadcast::channel::<String>(16384);
    let sender = tx.clone();
    vault.subscribe(move |e| {
        if let Ok(s) = serde_json::to_string(&json!({ "event": e })) {
            let _ = sender.send(s);
        }
    });
    vault.start_background();
    // MCP for agents: on its own port, published for `ox mcp` (see ox_core::instance).
    let _mcp = match ox_core::mcp::start(vault.clone()) {
        Ok((url, reg)) => {
            vault.set_mcp_url(Some(url));
            Some(reg)
        }
        Err(e) => {
            eprintln!("ox: the MCP server is off: {e}");
            None
        }
    };
    let _watcher = match ox_core::watch::watch(vault.clone()) {
        Ok(w) => Some(w),
        Err(e) => {
            eprintln!("ox: file watching is off: {e}");
            None
        }
    };
    let token = token.unwrap_or_else(random_token);
    let state = AppState {
        vault,
        events: tx,
        token: Arc::new(token.clone()),
        ui_dir: ui_dir.map(Arc::new),
    };
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .fallback(get(static_handler))
        .with_state(state);

    let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => l,
        Err(_) => tokio::net::TcpListener::bind(("127.0.0.1", 0)).await?,
    };
    let addr = listener.local_addr()?;
    let url = format!("http://{addr}/#token={token}");
    println!("ox: serving at {url}");
    if Assets::get("index.html").is_none() {
        eprintln!(
            "ox: this binary has no built-in UI; build it with `npm run build` in ui/ or pass --ui-dir"
        );
    }
    if open {
        open_app_window(&url);
    }
    axum::serve(listener, app)
        .with_graceful_shutdown(stop_signal())
        .await?;
    // Notebooks' kernels run in their own processes: stop them before leaving.
    let v = kernels_vault.clone();
    tokio::task::spawn_blocking(move || {
        v.kernels
            .shutdown_all_and_wait(std::time::Duration::from_secs(3))
    })
    .await?;
    Ok(())
}

/// Ctrl+C, or (on Unix) SIGTERM, as from `kill` or a service manager.
async fn stop_signal() {
    #[cfg(unix)]
    {
        let mut term =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = async { match term.as_mut() { Some(t) => { t.recv().await; } None => std::future::pending::<()>().await } } => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

async fn static_handler(State(st): State<AppState>, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    if path.split('/').any(|s| s == ".." || s.starts_with('.')) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let bytes: Option<Vec<u8>> = match &st.ui_dir {
        Some(dir) => tokio::fs::read(dir.join(path)).await.ok(),
        None => Assets::get(path).map(|f| f.data.into_owned()),
    };
    let Some(bytes) = bytes else {
        if path == "index.html" {
            return (StatusCode::OK, [(header::CONTENT_TYPE, "text/html")], "<h1>Ox</h1><p>The UI is not built. Run <code>npm run build</code> in <code>ui/</code>.</p>").into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };
    (
        [
            (header::CONTENT_TYPE, mime.as_ref().to_string()),
            (header::CACHE_CONTROL, cache.to_string()),
        ],
        bytes,
    )
        .into_response()
}

#[derive(Deserialize)]
struct WsQuery {
    token: Option<String>,
}

fn origin_ok(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|o| o.to_str().ok()) else {
        return true;
    };
    let host = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    let host = host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host);
    matches!(host, "127.0.0.1" | "localhost" | "[::1]") || origin.starts_with("tauri://")
}

async fn ws_handler(
    State(st): State<AppState>,
    Query(q): Query<WsQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if q.token.as_deref() != Some(st.token.as_str()) {
        return (StatusCode::UNAUTHORIZED, "bad or missing token").into_response();
    }
    if !origin_ok(&headers) {
        return (
            StatusCode::FORBIDDEN,
            "cross-origin connections are refused",
        )
            .into_response();
    }
    ws.max_message_size(256 << 20)
        .on_upgrade(move |socket| client(socket, st))
}

#[derive(Deserialize)]
struct Request {
    id: Value,
    method: String,
    #[serde(default)]
    params: Value,
}

async fn client(socket: WebSocket, st: AppState) {
    st.vault.ui_window(1);
    let (mut sink, mut stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(msg) = out_rx.recv().await {
            if sink.send(Message::Text(msg.into())).await.is_err() {
                break;
            }
        }
    });
    let mut events = st.events.subscribe();
    let ev_tx = out_tx.clone();
    let forwarder = tokio::spawn(async move {
        loop {
            match events.recv().await {
                Ok(e) => {
                    if ev_tx.send(e).is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // Too far behind: ask the client to resync everything.
                    let _ = ev_tx.send(json!({ "event": { "type": "resync" } }).to_string());
                }
                Err(_) => break,
            }
        }
    });
    while let Some(Ok(msg)) = stream.next().await {
        let Message::Text(text) = msg else { continue };
        let req: Request = match serde_json::from_str(&text) {
            Ok(r) => r,
            Err(e) => {
                let _ = out_tx.send(
                    json!({ "id": null, "error": { "code": "invalid", "message": e.to_string() } })
                        .to_string(),
                );
                continue;
            }
        };
        let vault = st.vault.clone();
        let tx = out_tx.clone();
        tokio::spawn(async move {
            let id = req.id.clone();
            let res =
                tokio::task::spawn_blocking(move || rpc::dispatch(&vault, &req.method, req.params))
                    .await;
            let reply = match res {
                Ok(Ok(result)) => json!({ "id": id, "result": result }),
                Ok(Err(e)) => json!({ "id": id, "error": e }),
                Err(e) => {
                    json!({ "id": id, "error": { "code": "internal", "message": e.to_string() } })
                }
            };
            let _ = tx.send(reply.to_string());
        });
    }
    forwarder.abort();
    drop(out_tx);
    let _ = writer.await;
    st.vault.ui_window(-1);
}
