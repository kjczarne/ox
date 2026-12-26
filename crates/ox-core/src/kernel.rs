//! Jupyter kernels for notebooks: the kernels installed on this computer (Jupyter kernelspecs),
//! one running kernel per notebook, its code cells run in order, and their outputs written into
//! the notebook as each cell finishes. While a cell runs, its outputs stream to the editor as
//! `kernel` events.
//!
//! The wire protocol comes from jupyter-zmq-client and jupyter-protocol (nteract's runtimed):
//! ZeroMQ written in Rust, so no C library. Kernels live on a small tokio runtime of their own;
//! the RPC calls (which run on blocking threads) hand work to it and return at once.
//!
//! A kernel is started only when a cell is run, in the notebook's folder, in its own process
//! group (so Ctrl+C in a terminal running `ox serve` does not reach it, and an interrupt reaches
//! everything it started). Its connection file and process ID are kept in `.ox/kernels/`, so a
//! kernel left over from a crash is stopped the next time the vault opens.

// Without the `kernels` feature, and on Android, kernels are found but never started, so the session
// machinery is unused there.
#![cfg_attr(
    not(all(feature = "kernels", not(target_os = "android"))),
    allow(dead_code, unused_imports)
)]

use crate::notebook::{J, Notebook, line_list};
use crate::vault::{Event, Vault};
use crate::widgets::{Captured, Widgets};
use jupyter_protocol::{
    CommClose, CommId, CommMsg, CommOpen, ConnectionInfo, ExecuteRequest, ExecutionState,
    InterruptRequest, JupyterKernelspec, JupyterMessage, JupyterMessageContent, KernelInfoRequest,
    ReplyStatus, ShutdownRequest, Transport,
};
#[cfg(all(feature = "kernels", not(target_os = "android")))]
use jupyter_zmq_client as jz;
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, Weak};
use std::time::{Duration, Instant};
use tokio::io::AsyncBufReadExt;
use tokio::sync::mpsc;

// ---------------------------------------------------------------------------------------------
// Installed kernels

/// A kernel installed on this computer: a Jupyter kernelspec.
#[derive(Serialize, Clone, Debug)]
pub struct KernelInfo {
    pub name: String,
    pub display_name: String,
    pub language: String,
    /// The kernelspec's folder.
    pub dir: PathBuf,
    #[serde(skip)]
    pub spec: JupyterKernelspec,
}

/// Where Jupyter keeps kernels (`<dir>/kernels/<name>/kernel.json`), in Jupyter's order:
/// `$JUPYTER_PATH`, the user's data folder, `extra` (the vault's `kernel_dirs`), then the
/// system's.
pub fn data_dirs(extra: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    if let Some(p) = std::env::var_os("JUPYTER_PATH") {
        out.extend(std::env::split_paths(&p).filter(|p| !p.as_os_str().is_empty()));
    }
    if let Some(d) = std::env::var_os("JUPYTER_DATA_DIR") {
        out.push(PathBuf::from(d));
    } else if cfg!(target_os = "macos") {
        out.extend(home.as_ref().map(|h| h.join("Library/Jupyter")));
    } else if cfg!(windows) {
        out.extend(std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("jupyter")));
    } else if let Some(x) = std::env::var_os("XDG_DATA_HOME") {
        out.push(PathBuf::from(x).join("jupyter"));
    } else {
        out.extend(home.as_ref().map(|h| h.join(".local/share/jupyter")));
    }
    out.extend(extra.iter().cloned());
    if cfg!(windows) {
        out.extend(std::env::var_os("PROGRAMDATA").map(|p| PathBuf::from(p).join("jupyter")));
    } else {
        out.push("/usr/local/share/jupyter".into());
        out.push("/usr/share/jupyter".into());
    }
    out
}

/// The installed kernels; where two folders have a kernel of the same name, the first wins.
pub fn list_kernels(extra: &[PathBuf]) -> Vec<KernelInfo> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in data_dirs(extra) {
        // A data folder holding `kernels/`, or a folder of kernels itself.
        let dir = if d.join("kernels").is_dir() {
            d.join("kernels")
        } else {
            d.clone()
        };
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if seen.contains(&name) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(e.path().join("kernel.json")) else {
                continue;
            };
            let Ok(spec) = serde_json::from_str::<JupyterKernelspec>(&text) else {
                continue;
            };
            seen.insert(name.clone());
            out.push(KernelInfo {
                name,
                display_name: spec.display_name.clone(),
                language: spec.language.clone(),
                dir: e.path(),
                spec,
            });
        }
    }
    out
}

/// The installed kernel named `name`, looking where the vault's settings say too.
pub fn find_kernel(v: &Vault, name: &str) -> Option<KernelInfo> {
    let extra = extra_dirs(&v.config(), v.root());
    list_kernels(&extra).into_iter().find(|k| k.name == name)
}

/// `[plugins.notebook] kernel_dirs`: more folders to look for kernels in.
pub fn extra_dirs(cfg: &crate::config::Config, root: &Path) -> Vec<PathBuf> {
    let Some(v) = cfg
        .plugins
        .get("notebook")
        .and_then(|p| p.get("kernel_dirs"))
    else {
        return vec![];
    };
    let list: Vec<String> = match v {
        Value::String(s) => s.lines().map(str::to_string).collect(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        _ => vec![],
    };
    list.iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let p = match (s.strip_prefix("~/"), std::env::var_os("HOME")) {
                (Some(rest), Some(h)) => PathBuf::from(h).join(rest),
                _ => PathBuf::from(s),
            };
            if p.is_absolute() { p } else { root.join(p) }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Outputs

/// An output of a running cell. Printed text is kept as it came (carriage returns and all) until
/// the cell finishes; other outputs are already in nbformat's form.
#[derive(Clone, Debug)]
enum Out {
    Stream { name: String, text: String },
    Data(J),
}

/// MIME types whose text nbformat stores as a list of lines.
fn is_text_mime(mime: &str) -> bool {
    mime.starts_with("text/") || mime == "image/svg+xml" || mime == "application/javascript"
}

/// A MIME bundle (`data`) in nbformat's form, from the message's JSON.
fn bundle(v: Option<&Value>) -> J {
    let Some(Value::Object(m)) = v else {
        return J::Obj(vec![]);
    };
    let mut keys: Vec<&String> = m.keys().collect();
    keys.sort();
    J::Obj(
        keys.into_iter()
            .map(|k| {
                let val = match &m[k] {
                    Value::String(s) if is_text_mime(k) => line_list(s),
                    other => J::from_value(other),
                };
                (k.clone(), val)
            })
            .collect(),
    )
}

fn obj(v: Option<&Value>) -> J {
    v.map(J::from_value).unwrap_or(J::Obj(vec![]))
}

/// An output message as nbformat stores it (`display_data`, `execute_result`, `error`), and
/// its display ID if it can be updated later.
fn data_output(content: &JupyterMessageContent) -> Option<(J, Option<String>)> {
    let v = serde_json::to_value(content).ok()?;
    let display_id = v
        .get("transient")
        .and_then(|t| t.get("display_id"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let out = match content {
        JupyterMessageContent::DisplayData(_) => J::Obj(vec![
            ("data".into(), bundle(v.get("data"))),
            ("metadata".into(), obj(v.get("metadata"))),
            ("output_type".into(), J::Str("display_data".into())),
        ]),
        JupyterMessageContent::ExecuteResult(_) => J::Obj(vec![
            ("data".into(), bundle(v.get("data"))),
            (
                "execution_count".into(),
                v.get("execution_count")
                    .map(J::from_value)
                    .unwrap_or(J::Null),
            ),
            ("metadata".into(), obj(v.get("metadata"))),
            ("output_type".into(), J::Str("execute_result".into())),
        ]),
        JupyterMessageContent::ErrorOutput(e) => J::Obj(vec![
            ("ename".into(), J::Str(e.ename.clone())),
            ("evalue".into(), J::Str(e.evalue.clone())),
            ("output_type".into(), J::Str("error".into())),
            (
                "traceback".into(),
                J::Arr(e.traceback.iter().map(|l| J::Str(l.clone())).collect()),
            ),
        ]),
        _ => return None,
    };
    Some((out, display_id))
}

/// Add printed text. Lines already ended are settled (a progress bar's last state); the line
/// still being written keeps its carriage returns until more text comes.
pub(crate) fn append_stream(text: &mut String, more: &str) {
    text.push_str(more);
    if text.contains('\r')
        && let Some(i) = text.rfind('\n')
    {
        let (done, rest) = text.split_at(i + 1);
        let settled = crate::notebook::after_returns(done);
        *text = format!("{settled}{rest}");
    }
}

impl Out {
    /// For the editor: as nbformat has it, with printed text as it came.
    fn to_value(&self) -> Value {
        match self {
            Out::Stream { name, text } => {
                json!({ "name": name, "output_type": "stream", "text": text })
            }
            Out::Data(j) => j.to_value(),
        }
    }

    /// For the file: printed text settled and in lines.
    fn to_j(&self) -> J {
        match self {
            Out::Stream { name, text } => J::Obj(vec![
                ("name".into(), J::Str(name.clone())),
                ("output_type".into(), J::Str("stream".into())),
                (
                    "text".into(),
                    line_list(&crate::notebook::after_returns(text)),
                ),
            ]),
            Out::Data(j) => j.clone(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Sessions

enum Cmd {
    Run(Vec<(String, String)>),
    Interrupt,
    Shutdown,
    /// A comm message from the page (widgets) to the kernel.
    Comm(CommOut),
}

/// A comm message from the page: `comm_open`, `comm_msg` or `comm_close`. The page chooses the
/// message ID, so it can match the kernel's answers to it.
#[derive(Debug, Clone)]
pub struct CommOut {
    pub msg_id: String,
    pub msg_type: String,
    pub comm_id: String,
    pub target_name: String,
    pub data: serde_json::Map<String, Value>,
    pub metadata: Value,
    pub buffers: Vec<Vec<u8>>,
}

impl CommOut {
    fn message(&self) -> Option<JupyterMessage> {
        let comm_id = CommId(self.comm_id.clone());
        let data = self.data.clone();
        let mut m: JupyterMessage = match self.msg_type.as_str() {
            "comm_open" => CommOpen {
                comm_id,
                target_name: self.target_name.clone(),
                data,
                target_module: None,
            }
            .into(),
            "comm_msg" => CommMsg { comm_id, data }.into(),
            "comm_close" => CommClose { comm_id, data }.into(),
            _ => return None,
        };
        if !self.msg_id.is_empty() {
            m.header.msg_id = self.msg_id.clone();
        }
        if !self.metadata.is_null() {
            m.metadata = self.metadata.clone();
        }
        m.buffers = self.buffers.iter().map(|b| b.clone().into()).collect();
        Some(m)
    }
}

#[derive(Serialize, Clone, Debug, Default)]
struct SessionState {
    /// starting, idle, busy
    state: String,
    queued: Vec<String>,
    running: Option<String>,
}

struct Session {
    id: u64,
    /// The notebook, or the paired note, the editor shows.
    path: Mutex<String>,
    /// Where outputs are written for a paired note: its sidecar.
    target: Mutex<Option<String>>,
    kernel: KernelInfo,
    tx: mpsc::UnboundedSender<Cmd>,
    state: Mutex<SessionState>,
    /// Its widgets, from the comm messages relayed both ways.
    widgets: Mutex<Widgets>,
}

/// The running kernels, one per notebook.
#[derive(Default)]
pub struct Kernels {
    rt: OnceLock<tokio::runtime::Runtime>,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    vault: OnceLock<Weak<Vault>>,
    next: AtomicU64,
    /// Kernels whose task has not ended yet.
    live: Arc<std::sync::atomic::AtomicUsize>,
}

impl Kernels {
    /// The vault the kernels write outputs to and send events through (set when it opens).
    pub fn set_vault(&self, v: Weak<Vault>) {
        let _ = self.vault.set(v);
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        self.rt.get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("ox-kernels")
                .enable_all()
                .build()
                .expect("a runtime for kernels")
        })
    }

    fn emit(&self, path: &str, data: Value) {
        if let Some(v) = self.vault.get().and_then(Weak::upgrade) {
            v.broadcast(Event::Kernel {
                path: path.to_string(),
                data,
            });
        }
    }

    /// What the notebook's kernel is doing.
    pub fn status(&self, path: &str) -> Value {
        match self.sessions.lock().get(path) {
            Some(s) => {
                let st = s.state.lock().clone();
                json!({ "state": st.state, "kernel": s.kernel.display_name, "name": s.kernel.name,
                        "queued": st.queued, "running": st.running })
            }
            None => json!({ "state": "off" }),
        }
    }

    /// Run `cells` (key, code) in the notebook's kernel, starting it (or replacing a kernel of
    /// another kind) first. For a paired note, `target` is its sidecar, where outputs go.
    pub fn run(
        &self,
        path: &str,
        target: Option<&str>,
        kernel: &KernelInfo,
        cells: Vec<(String, String)>,
    ) -> Value {
        let s = {
            let mut map = self.sessions.lock();
            match map.get(path) {
                Some(s) if s.kernel.name == kernel.name => s.clone(),
                old => {
                    if let Some(old) = old {
                        let _ = old.tx.send(Cmd::Shutdown);
                    }
                    let s = self.start(path, kernel.clone());
                    map.insert(path.to_string(), s.clone());
                    s
                }
            }
        };
        *s.target.lock() = target.map(str::to_string);
        let keys: Vec<String> = cells.iter().map(|(k, _)| k.clone()).collect();
        s.state.lock().queued.extend(keys.iter().cloned());
        let _ = s.tx.send(Cmd::Run(cells));
        json!({ "queued": keys, "kernel": s.kernel.display_name })
    }

    fn start(&self, path: &str, kernel: KernelInfo) -> Arc<Session> {
        let (tx, rx) = mpsc::unbounded_channel();
        let s = Arc::new(Session {
            id: self.next.fetch_add(1, Ordering::Relaxed),
            path: Mutex::new(path.to_string()),
            target: Mutex::new(None),
            kernel,
            tx,
            state: Mutex::new(SessionState {
                state: "starting".into(),
                ..Default::default()
            }),
            widgets: Mutex::new(Widgets::default()),
        });
        self.emit(
            path,
            json!({ "kind": "status", "state": "starting", "kernel": s.kernel.display_name }),
        );
        let vault = self.vault.get().cloned().unwrap_or_default();
        let sess = s.clone();
        let live = self.live.clone();
        live.fetch_add(1, Ordering::SeqCst);
        self.rt().spawn(async move {
            struct Live(Arc<std::sync::atomic::AtomicUsize>);
            impl Drop for Live {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::SeqCst);
                }
            }
            let _live = Live(live);
            let result = drive(&sess, rx, &vault).await;
            // The widgets as they were when the kernel stopped stay in the notebook.
            persist_widgets(&sess, &vault);
            let path = sess.path.lock().clone();
            let queued = std::mem::take(&mut sess.state.lock().queued);
            if let Some(v) = vault.upgrade() {
                {
                    let mut map = v.kernels.sessions.lock();
                    if map.get(&path).is_some_and(|x| x.id == sess.id) {
                        map.remove(&path);
                    }
                }
                for key in queued {
                    v.kernels
                        .emit(&path, json!({ "kind": "cell", "key": key, "state": "aborted" }));
                }
                let message = result.err();
                v.kernels.emit(
                    &path,
                    json!({ "kind": "status", "state": if message.is_some() { "dead" } else { "off" },
                            "kernel": sess.kernel.display_name, "message": message }),
                );
            }
        });
        s
    }

    /// Send a comm message from the page (widgets) to the notebook's kernel. Returns false if no
    /// kernel runs for it.
    pub fn comm(&self, path: &str, msg: CommOut) -> bool {
        self.sessions
            .lock()
            .get(path)
            .is_some_and(|s| s.tx.send(Cmd::Comm(msg)).is_ok())
    }

    /// Put the state of the widgets the notebook's outputs show into it: from its running
    /// kernel, else the state saved before, without widgets no output shows any more. Returns
    /// whether that changed the notebook.
    pub fn save_widgets_into(&self, path: &str, nb: &mut Notebook) -> bool {
        let session = self.sessions.lock().get(path).cloned();
        match session {
            Some(s) => save_widgets(&s.widgets.lock(), nb),
            None => save_widgets(&Widgets::default(), nb),
        }
    }

    /// Interrupt the cell that is running. Returns false if no kernel runs for the notebook.
    pub fn interrupt(&self, path: &str) -> bool {
        self.sessions
            .lock()
            .get(path)
            .is_some_and(|s| s.tx.send(Cmd::Interrupt).is_ok())
    }

    /// Stop the notebook's kernel.
    pub fn shutdown(&self, path: &str) -> bool {
        let s = self.sessions.lock().remove(path);
        s.is_some_and(|s| s.tx.send(Cmd::Shutdown).is_ok())
    }

    /// Stop the kernel and start a fresh one of the same kind. Returns false if none ran.
    pub fn restart(&self, path: &str) -> bool {
        let mut map = self.sessions.lock();
        let Some(old) = map.remove(path) else {
            return false;
        };
        let _ = old.tx.send(Cmd::Shutdown);
        let s = self.start(path, old.kernel.clone());
        *s.target.lock() = old.target.lock().clone();
        map.insert(path.to_string(), s);
        true
    }

    /// Notebooks renamed or moved: their kernels follow.
    pub fn renamed(&self, moves: &[(String, String)]) {
        let mut map = self.sessions.lock();
        for (from, to) in moves {
            if let Some(s) = map.remove(from) {
                *s.path.lock() = to.clone();
                let mut t = s.target.lock();
                if t.is_some() {
                    *t = Some(crate::notebook::sidecar_path(to));
                }
                drop(t);
                map.insert(to.clone(), s);
            }
        }
    }

    /// Stop every kernel (when Ox closes).
    pub fn shutdown_all(&self) {
        for (_, s) in self.sessions.lock().drain() {
            let _ = s.tx.send(Cmd::Shutdown);
        }
    }

    /// Stop every kernel and wait (up to `timeout`) until they have stopped.
    pub fn shutdown_all_and_wait(&self, timeout: Duration) {
        self.shutdown_all();
        let end = Instant::now() + timeout;
        while self.live.load(Ordering::SeqCst) > 0 && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Stop kernels left running by an Ox that is gone (a crash), and remove their files.
    pub fn cleanup_stale(root: &Path) {
        let dir = root.join(".ox/kernels");
        let Ok(rd) = std::fs::read_dir(&dir) else {
            return;
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let Some(stem) = name
                .strip_prefix("kernel-")
                .and_then(|s| s.strip_suffix(".pid"))
            else {
                continue;
            };
            // kernel-<ox pid>-<n>: leave kernels of an Ox that still runs.
            let owner: Option<u32> = stem.split('-').next().and_then(|p| p.parse().ok());
            if owner.is_some_and(|o| o == std::process::id() || process_alive(o)) {
                continue;
            }
            if let Some(pid) = std::fs::read_to_string(e.path())
                .ok()
                .and_then(|t| t.trim().parse::<u32>().ok())
            {
                stop_stale(pid, &format!("kernel-{stem}.json"));
            }
            let _ = std::fs::remove_file(e.path());
            let _ = std::fs::remove_file(dir.join(format!("kernel-{stem}.json")));
        }
    }
}

impl Drop for Kernels {
    fn drop(&mut self) {
        self.shutdown_all();
        if let Some(rt) = self.rt.take() {
            // Give the kernels a moment to stop; kill_on_drop ends the rest.
            rt.shutdown_timeout(Duration::from_secs(2));
        }
    }
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    // Signal 0 checks that the process exists without touching it.
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

#[cfg(not(unix))]
fn process_alive(_pid: u32) -> bool {
    false
}

/// Stop a kernel from an earlier run, if the process with that ID is still that kernel (its
/// command line names its connection file), so an unrelated process is never touched.
#[cfg(target_os = "linux")]
fn stop_stale(pid: u32, conn_file: &str) {
    let cmdline = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap_or_default();
    if String::from_utf8_lossy(&cmdline).contains(conn_file) {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGTERM);
            libc::kill(pid as i32, libc::SIGTERM);
        }
    }
}

#[cfg(not(target_os = "linux"))]
fn stop_stale(_pid: u32, _conn_file: &str) {}

/// Outputs of cells finished in a session, by key, with their run number.
type Finished = HashMap<String, (Vec<Out>, Option<i64>)>;

/// One cell being run.
struct Run {
    key: String,
    /// Its code (a paired note's sidecar records which code made the outputs).
    code: String,
    outputs: Vec<Out>,
    count: Option<i64>,
    started: Option<Instant>,
    reply: Option<ReplyStatus>,
    idle: bool,
    /// clear_output(wait=True): clear when the next output comes.
    clear_wait: bool,
    /// Outputs changed since they were last sent to the editor.
    dirty: bool,
}

fn err(what: &str, e: impl std::fmt::Display) -> String {
    format!("{what}: {e}")
}

/// Builds without the `kernels` feature, and Android, run no kernels.
#[cfg(not(all(feature = "kernels", not(target_os = "android"))))]
async fn drive(
    _sess: &Arc<Session>,
    _rx: mpsc::UnboundedReceiver<Cmd>,
    _vault: &Weak<Vault>,
) -> Result<(), String> {
    Err("Jupyter kernels do not run on this platform, or were left out of this build of Ox".into())
}

/// Start the kernel, connect, and serve the notebook's requests until it is shut down or dies.
/// Returns an error message when the kernel could not start or stopped by itself.
#[cfg(all(feature = "kernels", not(target_os = "android")))]
async fn drive(
    sess: &Arc<Session>,
    mut rx: mpsc::UnboundedReceiver<Cmd>,
    vault: &Weak<Vault>,
) -> Result<(), String> {
    let (root, kernels_dir) = {
        let v = vault.upgrade().ok_or("the vault closed")?;
        (v.root().to_path_buf(), v.root().join(".ox/kernels"))
    };
    std::fs::create_dir_all(&kernels_dir).map_err(|e| err("cannot create .ox/kernels", e))?;
    let emit = |data: Value| {
        if let Some(v) = vault.upgrade() {
            v.kernels.emit(&sess.path.lock(), data);
        }
    };
    let set_state = |f: &dyn Fn(&mut SessionState)| f(&mut sess.state.lock());

    // The connection file: five local ports and a random key that signs every message.
    let ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
    let ports = jz::peek_ports(ip, 5)
        .await
        .map_err(|e| err("no free ports", e))?;
    let info = ConnectionInfo {
        ip: ip.to_string(),
        transport: Transport::TCP,
        shell_port: ports[0],
        iopub_port: ports[1],
        stdin_port: ports[2],
        control_port: ports[3],
        hb_port: ports[4],
        key: uuid::Uuid::new_v4().simple().to_string(),
        signature_scheme: "hmac-sha256".into(),
        kernel_name: Some(sess.kernel.name.clone()),
    };
    let stem = format!("kernel-{}-{}", std::process::id(), sess.id);
    let conn_file = kernels_dir.join(format!("{stem}.json"));
    let pid_file = kernels_dir.join(format!("{stem}.pid"));
    write_private(&conn_file, &serde_json::to_string_pretty(&info).unwrap())
        .map_err(|e| err("cannot write the connection file", e))?;
    struct Cleanup(PathBuf, PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
            let _ = std::fs::remove_file(&self.1);
        }
    }
    let _cleanup = Cleanup(conn_file.clone(), pid_file.clone());

    // The kernel's process, in the notebook's folder.
    let argv = &sess.kernel.spec.argv;
    if argv.is_empty() {
        return Err(format!("the kernel {} has no command", sess.kernel.name));
    }
    let fill = |a: &str| {
        a.replace("{connection_file}", &conn_file.to_string_lossy())
            .replace("{resource_dir}", &sess.kernel.dir.to_string_lossy())
    };
    let folder = crate::index::parent(&sess.path.lock()).to_string();
    let mut cmd = tokio::process::Command::new(fill(&argv[0]));
    cmd.args(argv[1..].iter().map(|a| fill(a)))
        .current_dir(root.join(folder))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true);
    if let Some(env) = &sess.kernel.spec.env {
        cmd.envs(env);
    }
    #[cfg(unix)]
    cmd.process_group(0);
    // On Linux the kernel also stops when Ox's process ends, however it ends (a crash, a kill).
    #[cfg(target_os = "linux")]
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = cmd.spawn().map_err(|e| {
        format!(
            "could not start {} ({}): {e}",
            sess.kernel.display_name, argv[0]
        )
    })?;
    let pid = child.id();
    if let Some(pid) = pid {
        let _ = std::fs::write(&pid_file, pid.to_string());
    }
    // The last lines the kernel printed, to say why it stopped.
    let tail = Arc::new(Mutex::new(VecDeque::<String>::new()));
    if let Some(stderr) = child.stderr.take() {
        let tail = tail.clone();
        tokio::spawn(async move {
            let mut lines = tokio::io::BufReader::new(stderr).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let mut t = tail.lock();
                t.push_back(l);
                if t.len() > 12 {
                    t.pop_front();
                }
            }
        });
    }
    let why = |code: Option<std::process::ExitStatus>| {
        let t: Vec<String> = tail.lock().iter().cloned().collect();
        let status = code.map(|c| format!(" ({c})")).unwrap_or_default();
        if t.is_empty() {
            format!("the kernel stopped{status}")
        } else {
            format!("the kernel stopped{status}:\n{}", t.join("\n"))
        }
    };

    let session_id = uuid::Uuid::new_v4().to_string();
    let identity = jz::peer_identity_for_session(&session_id).map_err(|e| err("connect", e))?;
    let mut shell = jz::create_client_shell_connection_with_identity(&info, &session_id, identity)
        .await
        .map_err(|e| err("connect", e))?;
    let mut iopub = jz::create_client_iopub_connection(&info, "", &session_id)
        .await
        .map_err(|e| err("connect", e))?;
    let mut control = jz::create_client_control_connection(&info, &session_id)
        .await
        .map_err(|e| err("connect", e))?;

    // Ready when the kernel answers and its broadcasts reach us (asking again until they do,
    // as Jupyter does: a subscription takes a moment to join).
    let ready = async {
        loop {
            shell
                .send(KernelInfoRequest {}.into())
                .await
                .map_err(|e| err("connect", e))?;
            if let Ok(Ok(_)) = tokio::time::timeout(Duration::from_millis(700), iopub.read()).await
            {
                return Ok::<(), String>(());
            }
        }
    };
    tokio::select! {
        r = ready => r?,
        status = child.wait() => return Err(why(status.ok())),
        _ = tokio::time::sleep(Duration::from_secs(120)) => {
            return Err(format!("{} did not start within two minutes", sess.kernel.display_name));
        }
    }
    set_state(&|s| s.state = "idle".into());
    emit(json!({ "kind": "status", "state": "idle", "kernel": sess.kernel.display_name }));

    let mut runs: HashMap<String, Run> = HashMap::new();
    // Display IDs (outputs updated later, such as progress widgets) → (cell, output index).
    let mut displays: HashMap<String, (String, usize)> = HashMap::new();
    // Outputs of cells finished in this session, for display updates.
    let mut finished: Finished = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_millis(120));
    // Comm messages the page sent: it waits for the kernel to be idle after each (widgets
    // throttle their updates by it).
    let mut page_msgs: HashSet<String> = HashSet::new();
    let buffers_of =
        |m: &JupyterMessage| -> Vec<Vec<u8>> { m.buffers.iter().map(|b| b.to_vec()).collect() };

    let cell_event = |run: &Run, state: &str| -> Value {
        json!({ "kind": "cell", "key": run.key, "state": state, "execution_count": run.count,
                "outputs": run.outputs.iter().map(Out::to_value).collect::<Vec<_>>() })
    };

    loop {
        tokio::select! {
            cmd = rx.recv() => match cmd {
                Some(Cmd::Run(cells)) => {
                    for (key, code) in cells {
                        let msg: JupyterMessage = ExecuteRequest::new(code.clone()).into();
                        let id = msg.header.msg_id.clone();
                        shell.send(msg).await.map_err(|e| err("send", e))?;
                        emit(json!({ "kind": "cell", "key": key, "state": "queued" }));
                        runs.insert(id, Run { key, code, outputs: vec![], count: None, started: None, reply: None,
                                              idle: false, clear_wait: false, dirty: false });
                    }
                }
                Some(Cmd::Interrupt) => interrupt(&sess.kernel, &mut control, pid).await,
                Some(Cmd::Comm(c)) => {
                    {
                        let mut w = sess.widgets.lock();
                        match c.msg_type.as_str() {
                            "comm_open" if c.target_name == crate::widgets::TARGET => w.open(&c.comm_id, &c.data, &c.buffers),
                            "comm_msg" => { w.message(&c.comm_id, &c.data, &c.buffers, false); }
                            "comm_close" => w.close(&c.comm_id),
                            _ => {}
                        }
                    }
                    if let Some(msg) = c.message() {
                        if page_msgs.len() > 10_000 { page_msgs.clear(); }
                        page_msgs.insert(msg.header.msg_id.clone());
                        shell.send(msg).await.map_err(|e| err("send", e))?;
                    }
                }
                None | Some(Cmd::Shutdown) => {
                    let _ = control.send(ShutdownRequest { restart: false }.into()).await;
                    if tokio::time::timeout(Duration::from_secs(3), child.wait()).await.is_err() {
                        kill_group(pid);
                        let _ = child.kill().await;
                    }
                    return Ok(());
                }
            },
            m = shell.read() => {
                let m = m.map_err(|e| err("read", e))?;
                let Some(parent) = m.parent_header.as_ref().map(|h| h.msg_id.clone()) else { continue };
                if let JupyterMessageContent::ExecuteReply(r) = &m.content
                    && let Some(run) = runs.get_mut(&parent)
                {
                    if r.execution_count.value() > 0 {
                        run.count = Some(r.execution_count.value() as i64);
                    }
                    run.reply = Some(r.status.clone());
                    if matches!(r.status, ReplyStatus::Aborted) || run.idle {
                        let run = runs.remove(&parent).unwrap();
                        finish(sess, vault, run, &mut finished, &emit);
                        if runs.is_empty() {
                            set_state(&|st| { st.state = "idle".into(); st.running = None; });
                            emit(json!({ "kind": "status", "state": "idle", "kernel": sess.kernel.display_name }));
                        }
                    }
                }
            },
            m = iopub.read() => {
                let m = m.map_err(|e| err("read", e))?;
                let parent = m.parent_header.as_ref().map(|h| h.msg_id.clone());
                // Widgets: comm messages go to the page, and the core keeps their state.
                match &m.content {
                    JupyterMessageContent::CommOpen(c) => {
                        if c.target_name == crate::widgets::TARGET {
                            sess.widgets.lock().open(&c.comm_id.0, &c.data, &buffers_of(&m));
                        }
                        emit(comm_event(&m, &c.data));
                        continue;
                    }
                    JupyterMessageContent::CommMsg(c) => {
                        let data = sess.widgets.lock().message(&c.comm_id.0, &c.data, &buffers_of(&m), true);
                        if let Some(data) = data { emit(comm_event(&m, &data)); }
                        continue;
                    }
                    JupyterMessageContent::CommClose(c) => {
                        sess.widgets.lock().close(&c.comm_id.0);
                        emit(comm_event(&m, &c.data));
                        continue;
                    }
                    JupyterMessageContent::Status(s)
                        if matches!(s.execution_state, ExecutionState::Idle)
                            && parent.as_ref().is_some_and(|p| page_msgs.remove(p)) =>
                    {
                        emit(json!({ "kind": "comm_idle", "msg_id": parent }));
                        continue;
                    }
                    _ => {}
                }
                // What code inside an Output widget prints or shows goes to the widget.
                let capture = parent.as_ref().and_then(|p| sess.widgets.lock().capturing(p));
                if let Some(comm) = capture {
                    let c = match &m.content {
                        JupyterMessageContent::StreamContent(st) => Some(Captured::Stream {
                            name: serde_json::to_value(&st.name).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "stdout".into()),
                            text: st.text.clone(),
                        }),
                        JupyterMessageContent::ClearOutput(c) => Some(Captured::Clear { wait: c.wait }),
                        other => data_output(other).map(|(j, _)| Captured::Output(j.to_value())),
                    };
                    if let Some(c) = c {
                        sess.widgets.lock().capture(&comm, c);
                        continue;
                    }
                }
                let Some(parent) = parent else { continue };
                if let JupyterMessageContent::UpdateDisplayData(u) = &m.content {
                    let Some(id) = &u.transient.display_id else { continue };
                    let Some((key, i)) = displays.get(id).cloned() else { continue };
                    let fresh = JupyterMessageContent::DisplayData(jupyter_protocol::DisplayData {
                        data: u.data.clone(), metadata: u.metadata.clone(), transient: None });
                    let Some((j, _)) = data_output(&fresh) else { continue };
                    if let Some(run) = runs.values_mut().find(|r| r.key == key) {
                        if let Some(o) = run.outputs.get_mut(i) { *o = Out::Data(j); run.dirty = true; }
                    } else if let Some((outs, count)) = finished.get_mut(&key)
                        && let Some(o) = outs.get_mut(i)
                    {
                        *o = Out::Data(j);
                        let (outs, count) = (outs.clone(), *count);
                        persist(sess, vault, &key, &outs, count, None);
                        emit(json!({ "kind": "cell", "key": key, "state": "done", "execution_count": count,
                                     "outputs": outs.iter().map(Out::to_value).collect::<Vec<_>>() }));
                    }
                    continue;
                }
                let Some(run) = runs.get_mut(&parent) else { continue };
                match &m.content {
                    JupyterMessageContent::Status(s) => match s.execution_state {
                        ExecutionState::Busy if run.started.is_none() => {
                            run.started = Some(Instant::now());
                            run.outputs.clear();
                            let key = run.key.clone();
                            set_state(&|st| {
                                st.state = "busy".into();
                                st.queued.retain(|k| *k != key);
                                st.running = Some(key.clone());
                            });
                            emit(json!({ "kind": "status", "state": "busy", "kernel": sess.kernel.display_name }));
                            emit(cell_event(run, "running"));
                        }
                        ExecutionState::Idle => {
                            run.idle = true;
                            if run.reply.is_some() {
                                let run = runs.remove(&parent).unwrap();
                                finish(sess, vault, run, &mut finished, &emit);
                                if runs.is_empty() {
                                    set_state(&|st| { st.state = "idle".into(); st.running = None; });
                                    emit(json!({ "kind": "status", "state": "idle", "kernel": sess.kernel.display_name }));
                                }
                            }
                        }
                        _ => {}
                    },
                    JupyterMessageContent::ExecuteInput(i) => run.count = Some(i.execution_count.value() as i64),
                    JupyterMessageContent::ClearOutput(c) => {
                        if c.wait { run.clear_wait = true } else { run.outputs.clear(); run.dirty = true }
                    }
                    content => {
                        if run.clear_wait {
                            run.outputs.clear();
                            run.clear_wait = false;
                        }
                        if let JupyterMessageContent::StreamContent(s) = content {
                            let name = serde_json::to_value(&s.name).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_else(|| "stdout".into());
                            match run.outputs.last_mut() {
                                Some(Out::Stream { name: n, text }) if *n == name => append_stream(text, &s.text),
                                _ => {
                                    let mut text = String::new();
                                    append_stream(&mut text, &s.text);
                                    run.outputs.push(Out::Stream { name, text });
                                }
                            }
                            run.dirty = true;
                        } else if let Some((j, display_id)) = data_output(content) {
                            if let Some(id) = display_id {
                                displays.insert(id, (run.key.clone(), run.outputs.len()));
                            }
                            run.outputs.push(Out::Data(j));
                            run.dirty = true;
                        }
                    }
                }
            },
            status = child.wait() => return Err(why(status.ok())),
            _ = tick.tick() => {
                for run in runs.values_mut().filter(|r| r.dirty) {
                    run.dirty = false;
                    emit(cell_event(run, "running"));
                }
                // Outputs captured by Output widgets: to the page, and to the kernel (as
                // JupyterLab's page sends them, so `out.outputs` has them).
                let captured = sess.widgets.lock().take_dirty();
                for (comm_id, outputs) in captured {
                    let data = json!({ "method": "update", "state": { "outputs": outputs }, "buffer_paths": [] });
                    let c = CommOut {
                        msg_id: String::new(), msg_type: "comm_msg".into(), comm_id: comm_id.clone(),
                        target_name: String::new(), data: data.as_object().cloned().unwrap_or_default(),
                        metadata: Value::Null, buffers: vec![],
                    };
                    let Some(msg) = c.message() else { continue };
                    emit(json!({ "kind": "comm", "msg_type": "comm_msg", "comm_id": comm_id, "data": data,
                                 "metadata": {}, "buffers": [], "msg_id": msg.header.msg_id, "parent": null }));
                    shell.send(msg).await.map_err(|e| err("send", e))?;
                }
            },
        }
    }
}

/// A cell is done: write its outputs into the notebook and tell the editor.
fn finish(
    sess: &Session,
    vault: &Weak<Vault>,
    run: Run,
    finished: &mut Finished,
    emit: &dyn Fn(Value),
) {
    {
        let mut st = sess.state.lock();
        st.queued.retain(|k| *k != run.key);
        if st.running.as_deref() == Some(run.key.as_str()) {
            st.running = None;
        }
    }
    if matches!(run.reply, Some(ReplyStatus::Aborted)) {
        emit(json!({ "kind": "cell", "key": run.key, "state": "aborted" }));
        return;
    }
    persist(
        sess,
        vault,
        &run.key,
        &run.outputs,
        run.count,
        Some(&run.code),
    );
    let failed = matches!(run.reply, Some(ReplyStatus::Error))
        || run.outputs.iter().any(|o| matches!(o, Out::Data(j) if j.get("output_type").and_then(J::as_str) == Some("error")));
    emit(json!({
        "kind": "cell", "key": run.key, "state": if failed { "error" } else { "done" },
        "execution_count": run.count,
        "ms": run.started.map(|t| t.elapsed().as_millis() as u64),
        "ran": crate::notebook::fnv(&run.code),
        "outputs": run.outputs.iter().map(Out::to_value).collect::<Vec<_>>(),
    }));
    finished.insert(run.key, (run.outputs, run.count));
}

fn persist(
    sess: &Session,
    vault: &Weak<Vault>,
    key: &str,
    outputs: &[Out],
    count: Option<i64>,
    code: Option<&str>,
) {
    let Some(v) = vault.upgrade() else { return };
    let path = sess.path.lock().clone();
    let target = sess.target.lock().clone();
    let outs: Vec<J> = outputs.iter().map(Out::to_j).collect();
    let paired = target.is_some();
    let file = target.unwrap_or_else(|| path.clone());
    let result = v.update_notebook(&file, |nb: &mut Notebook| {
        let changed = nb.set_outputs(key, outs, count) | save_widgets(&sess.widgets.lock(), nb);
        // A sidecar records which code made the outputs, and that Ox wrote it.
        if paired {
            if let Some(code) = code {
                nb.set_ran(key, code);
            }
            nb.seal();
        }
        changed || paired
    });
    if let Err(e) = result {
        v.kernels.emit(
            &path,
            json!({ "kind": "status", "state": "idle", "kernel": sess.kernel.display_name,
                    "message": format!("Outputs not saved: {e}") }),
        );
    }
}

/// The state of the widgets `nb`'s outputs show, saved in it. Returns whether it changed.
fn save_widgets(w: &Widgets, nb: &mut Notebook) -> bool {
    let roots = nb.widget_roots();
    let old = nb.widget_state();
    let state = w.saved(&roots, old.as_ref());
    nb.set_widget_state(state.as_ref())
}

/// The kernel stopped: keep its widgets' last state in the notebook.
fn persist_widgets(sess: &Session, vault: &Weak<Vault>) {
    if sess.widgets.lock().is_empty() {
        return;
    }
    let Some(v) = vault.upgrade() else { return };
    let file = sess
        .target
        .lock()
        .clone()
        .unwrap_or_else(|| sess.path.lock().clone());
    let paired = sess.target.lock().is_some();
    let _ = v.update_notebook(&file, |nb: &mut Notebook| {
        let changed = save_widgets(&sess.widgets.lock(), nb);
        if changed && paired {
            nb.seal();
        }
        changed
    });
}

/// A comm message from the kernel, as the page gets it.
fn comm_event(m: &JupyterMessage, data: &serde_json::Map<String, Value>) -> Value {
    let (msg_type, comm_id, target) = match &m.content {
        JupyterMessageContent::CommOpen(c) => {
            ("comm_open", c.comm_id.0.clone(), c.target_name.clone())
        }
        JupyterMessageContent::CommMsg(c) => ("comm_msg", c.comm_id.0.clone(), String::new()),
        JupyterMessageContent::CommClose(c) => ("comm_close", c.comm_id.0.clone(), String::new()),
        _ => ("", String::new(), String::new()),
    };
    let buffers: Vec<Vec<u8>> = m.buffers.iter().map(|b| b.to_vec()).collect();
    json!({
        "kind": "comm", "msg_type": msg_type, "comm_id": comm_id, "target_name": target,
        "data": data, "metadata": m.metadata, "buffers": crate::widgets::encode_buffers(&buffers),
        "msg_id": m.header.msg_id, "parent": m.parent_header.as_ref().map(|h| h.msg_id.clone()),
    })
}

#[cfg(all(feature = "kernels", not(target_os = "android")))]
async fn interrupt(
    kernel: &KernelInfo,
    control: &mut jz::ClientControlConnection,
    pid: Option<u32>,
) {
    let by_message = kernel.spec.interrupt_mode.as_deref() == Some("message");
    #[cfg(unix)]
    if !by_message && let Some(pid) = pid {
        // The kernel's whole process group, as Jupyter does.
        unsafe {
            libc::kill(-(pid as i32), libc::SIGINT);
        }
        return;
    }
    let _ = (by_message, pid);
    let _ = control.send(InterruptRequest {}.into()).await;
}

fn kill_group(pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid {
        unsafe {
            libc::kill(-(pid as i32), libc::SIGKILL);
        }
    }
    let _ = pid;
}

/// Write a file only its owner can read (the connection file holds the signing key).
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        f.write_all(text.as_bytes())
    }
    #[cfg(not(unix))]
    std::fs::write(path, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernels_are_found_in_jupyter_folders() {
        let d = tempfile::tempdir().unwrap();
        let k = d.path().join("kernels/reports");
        std::fs::create_dir_all(&k).unwrap();
        std::fs::write(
            k.join("kernel.json"),
            r#"{"argv": ["python", "-m", "ipykernel_launcher", "-f", "{connection_file}"], "display_name": "Python 3 (reports)", "language": "python"}"#,
        )
        .unwrap();
        std::fs::create_dir_all(d.path().join("kernels/broken")).unwrap();
        std::fs::write(d.path().join("kernels/broken/kernel.json"), "{").unwrap();
        let found = list_kernels(&[d.path().to_path_buf()]);
        let mine: Vec<&KernelInfo> = found
            .iter()
            .filter(|k| k.dir.starts_with(d.path()))
            .collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(
            (
                mine[0].name.as_str(),
                mine[0].display_name.as_str(),
                mine[0].language.as_str()
            ),
            ("reports", "Python 3 (reports)", "python")
        );
        // A folder of kernels works as well as a data folder.
        assert!(
            list_kernels(&[d.path().join("kernels")])
                .iter()
                .any(|k| k.name == "reports")
        );
    }

    /// Not a test: the kernel the tests below start, run as this test binary with
    /// `OX_FAKE_KERNEL` set (see `fake_kernelspec`). Code is echoed back as printed text;
    /// `1/0` raises an error and `fig` shows a Plotly figure.
    #[test]
    fn fake_kernel_process() {
        let Some(kind) = std::env::var_os("OX_FAKE_KERNEL") else {
            return;
        };
        let Some(conn) = std::env::args().find(|a| a.ends_with(".json")) else {
            return;
        };
        if kind == "widgets" {
            crate::testkernel::run(Path::new(&conn)).unwrap();
            return;
        }
        use jupyter_protocol::{DisplayData, ErrorOutput, Media, MediaType};
        use jz::{CannedResponse, TestKernel, TestKernelConfig};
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
                                json!({ "data": [{ "type": "bar", "y": [1, 3] }], "layout": {} }),
                            )),
                            MediaType::Plain("Figure()".into()),
                        ]),
                    ))],
                },
            );
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(async {
            let h = TestKernel::start_from_file(&conn, config).await.unwrap();
            let _ = h.await;
        });
    }

    /// A kernelspec folder whose kernel is `fake_kernel_process`.
    /// Tests that start a kernel run one at a time. A kernel's ports are found free and bound a
    /// moment later, so two kernels starting at once can pick the same port, and one of them
    /// then never answers (the suite failed so, rarely, under load).
    fn one_kernel_at_a_time() -> std::sync::MutexGuard<'static, ()> {
        static KERNELS: std::sync::Mutex<()> = std::sync::Mutex::new(());
        KERNELS.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn fake_kernelspec(dir: &Path) {
        fake_kernelspec_as(dir, "fake", "1");
    }

    /// A kernelspec that runs this test binary as a kernel: jupyter-zmq-client's test kernel,
    /// or (`kind` "widgets") Ox's stand-in widget kernel.
    fn fake_kernelspec_as(dir: &Path, name: &str, kind: &str) {
        let k = dir.join("kernels").join(name);
        std::fs::create_dir_all(&k).unwrap();
        let exe = std::env::current_exe().unwrap();
        let spec = json!({
            "argv": [exe, "--exact", "kernel::tests::fake_kernel_process", "--nocapture", "{connection_file}"],
            "display_name": if kind == "widgets" { "Widget kernel" } else { "Fake kernel" },
            "language": "python",
            "env": { "OX_FAKE_KERNEL": kind },
        });
        std::fs::write(k.join("kernel.json"), spec.to_string()).unwrap();
    }

    #[test]
    fn widgets_are_relayed_both_ways_and_saved() {
        let _one = one_kernel_at_a_time();
        let d = tempfile::tempdir().unwrap();
        let vault_dir = d.path().join("vault");
        let jupyter = d.path().join("jupyter");
        fake_kernelspec_as(&jupyter, "wk", "widgets");
        std::fs::create_dir_all(vault_dir.join(".ox")).unwrap();
        std::fs::write(
            vault_dir.join(".ox/config.toml"),
            format!(
                "[plugins.notebook]\nkernel_dirs = [{:?}]\n",
                jupyter.to_string_lossy()
            ),
        )
        .unwrap();
        let nb = Notebook::from_markdown("# W\n\n```python\nwidgets\n```\n", "python");
        std::fs::write(vault_dir.join("W.ipynb"), nb.to_json()).unwrap();
        let v = Vault::open(&vault_dir).unwrap();
        let events = Arc::new(Mutex::new(Vec::<Value>::new()));
        let ev = events.clone();
        v.subscribe(move |e| {
            if let Event::Kernel { data, .. } = e {
                ev.lock().push(data.clone());
            }
        });
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        let read = || {
            Notebook::parse(&std::fs::read_to_string(vault_dir.join("W.ipynb")).unwrap()).unwrap()
        };
        let wait = |what: &str, ok: &dyn Fn() -> bool| {
            let deadline = Instant::now() + Duration::from_secs(30);
            while !ok() {
                assert!(Instant::now() < deadline, "{what}: {:#?}", events.lock());
                std::thread::sleep(Duration::from_millis(30));
            }
        };
        // Sending to a notebook with no kernel says so.
        let page = |id: &str, comm: &str, data: Value| json!({ "path": "W.ipynb", "msg_id": id, "msg_type": "comm_msg", "comm_id": comm, "data": data });
        let r = call("kernel.comm", page("p0", "slider1", json!({}))).unwrap();
        assert_eq!(r["ok"], false);
        call("kernel.select", json!({ "path": "W.ipynb", "name": "wk" })).unwrap();
        call(
            "kernel.run",
            json!({ "path": "W.ipynb", "keys": nb.code_keys() }),
        )
        .unwrap();
        wait("the widgets show", &|| read().widget_roots().len() == 2);
        // The kernel opened the models; the page heard, with the protocol version.
        let opens: Vec<Value> = events
            .lock()
            .iter()
            .filter(|e| e["kind"] == "comm" && e["msg_type"] == "comm_open")
            .cloned()
            .collect();
        assert_eq!(opens.len(), 5);
        assert_eq!(opens[2]["comm_id"], "slider1");
        assert_eq!(opens[2]["target_name"], "jupyter.widget");
        assert_eq!(opens[2]["metadata"]["version"], "2.1.0");
        assert_eq!(opens[2]["data"]["state"]["value"], 3);
        // As ipywidgets sends them: a style's view is the base StyleView.
        assert_eq!(
            opens[1]["data"]["state"]["_view_name"], "StyleView",
            "{:#}",
            opens[1]
        );
        assert_eq!(
            opens[1]["data"]["state"]["_view_module"],
            "@jupyter-widgets/base"
        );
        // Saved with the outputs: what they show and what that refers to.
        let saved = read().widget_state().unwrap();
        let ids: HashSet<String> = saved["state"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        assert_eq!(
            ids,
            ["lay1", "sty1", "slider1", "outlay1", "out1"]
                .map(String::from)
                .into()
        );
        assert_eq!(saved["state"]["slider1"]["state"]["value"], 3);

        // The page moves the slider: the kernel echoes it, prints into the Output widget (which
        // the core captures and sends to both sides), and the page hears it went idle.
        let r = call(
            "kernel.comm",
            page(
                "p1",
                "slider1",
                json!({ "method": "update", "state": { "value": 7 }, "buffer_paths": [] }),
            ),
        )
        .unwrap();
        assert_eq!(r["ok"], true);
        let has = |f: &dyn Fn(&Value) -> bool| events.lock().iter().any(f);
        wait("the slider's print reaches the Output widget", &|| {
            has(&|e| {
                e["comm_id"] == "out1" && e["data"]["state"]["outputs"][0]["text"] == "n = 7\n"
            })
        });
        wait("the page hears the kernel is idle", &|| {
            has(&|e| e["kind"] == "comm_idle" && e["msg_id"] == "p1")
        });
        assert!(has(&|e| e["comm_id"] == "slider1"
            && e["data"]["method"] == "echo_update"
            && e["parent"] == "p1"));
        // The print went to the widget, not to the cell.
        let cell_outs = read().cells()[1].get("outputs").unwrap().to_value();
        assert_eq!(cell_outs.as_array().unwrap().len(), 2, "{cell_outs}");
        // The kernel got the captured outputs too, and its echo is not sent back to the page.
        call(
            "kernel.comm",
            json!({ "path": "W.ipynb", "msg_id": "c1", "msg_type": "comm_open", "comm_id": "ctl",
                    "target_name": "jupyter.widget.control", "data": {}, "metadata": { "version": "1.0.0" } }),
        )
        .unwrap();
        call(
            "kernel.comm",
            page("c2", "ctl", json!({ "method": "request_states" })),
        )
        .unwrap();
        wait("the kernel sends every widget's state", &|| {
            has(&|e| e["data"]["method"] == "update_states")
        });
        let states = events
            .lock()
            .iter()
            .find(|e| e["data"]["method"] == "update_states")
            .unwrap()["data"]["states"]
            .clone();
        assert_eq!(states["slider1"]["state"]["value"], 7);
        assert_eq!(states["out1"]["state"]["outputs"][0]["text"], "n = 7\n");
        assert!(!has(
            &|e| e["comm_id"] == "out1" && e["data"]["method"] == "echo_update"
        ));

        // Saving the notebook from the editor saves the widgets as they are now.
        let text = read().view().text;
        call("note.write", json!({ "path": "W.ipynb", "content": text })).unwrap();
        let saved = read().widget_state().unwrap();
        assert_eq!(saved["state"]["slider1"]["state"]["value"], 7);
        assert_eq!(
            saved["state"]["out1"]["state"]["outputs"][0]["text"],
            "n = 7\n"
        );
        assert!(saved["state"].get("ctl").is_none());

        // The page moves it again and the kernel stops: the last state stays.
        call(
            "kernel.comm",
            page(
                "p2",
                "slider1",
                json!({ "method": "update", "state": { "value": 9 }, "buffer_paths": [] }),
            ),
        )
        .unwrap();
        wait("idle again", &|| {
            has(&|e| e["kind"] == "comm_idle" && e["msg_id"] == "p2")
        });
        call("kernel.shutdown", json!({ "path": "W.ipynb" })).unwrap();
        wait("the state is saved when the kernel stops", &|| {
            read()
                .widget_state()
                .is_some_and(|s| s["state"]["slider1"]["state"]["value"] == 9)
        });
        // The editor gets it to show the widgets without a kernel.
        let payload = call("note.read", json!({ "path": "W.ipynb" })).unwrap();
        assert_eq!(
            payload["notebook"]["widgets"]["state"]["slider1"]["state"]["value"],
            9
        );
        // Clearing the outputs drops the state.
        call("kernel.clear", json!({ "path": "W.ipynb" })).unwrap();
        assert!(read().widget_state().is_none());
    }

    #[test]
    fn cells_run_in_a_kernel_and_their_outputs_are_saved() {
        let _one = one_kernel_at_a_time();
        let d = tempfile::tempdir().unwrap();
        let vault_dir = d.path().join("vault");
        let jupyter = d.path().join("jupyter");
        fake_kernelspec(&jupyter);
        std::fs::create_dir_all(vault_dir.join(".ox")).unwrap();
        std::fs::write(
            vault_dir.join(".ox/config.toml"),
            format!(
                "[plugins.notebook]\nkernel_dirs = [{:?}]\n",
                jupyter.to_string_lossy()
            ),
        )
        .unwrap();
        let mut nb = Notebook::from_markdown(
            "# Run\n\n```python\nhi\n```\n\n```python\n1/0\n```\n\n```python\nfig\n```\n",
            "python",
        );
        let keys = nb.code_keys();
        nb.set_outputs(&keys[0], vec![line_list("stale")], Some(9));
        std::fs::write(vault_dir.join("Run.ipynb"), nb.to_json()).unwrap();
        let v = Vault::open(&vault_dir).unwrap();
        let events = Arc::new(Mutex::new(Vec::<Value>::new()));
        let ev = events.clone();
        v.subscribe(move |e| {
            if let Event::Kernel { data, .. } = e {
                ev.lock().push(data.clone());
            }
        });
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        // Without a kernel chosen, running asks for one.
        let e = call("kernel.run", json!({ "path": "Run.ipynb", "keys": keys })).unwrap_err();
        assert_eq!(e.code, "no_kernel");
        let listed = call("kernel.list", json!({})).unwrap();
        assert!(
            listed["kernels"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["name"] == "fake")
        );
        call(
            "kernel.select",
            json!({ "path": "Run.ipynb", "name": "fake" }),
        )
        .unwrap();
        let r = call("kernel.run", json!({ "path": "Run.ipynb", "keys": keys })).unwrap();
        assert_eq!(r["kernel"], "Fake kernel");
        // Wait for the last cell's outputs in the file.
        let read = || {
            Notebook::parse(&std::fs::read_to_string(vault_dir.join("Run.ipynb")).unwrap()).unwrap()
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        let cell = |nb: &Notebook, i: usize| {
            nb.cells()
                .iter()
                .filter(|c| c.get("cell_type").and_then(J::as_str) == Some("code"))
                .nth(i)
                .unwrap()
                .to_value()
        };
        loop {
            let nb = read();
            if cell(&nb, 2)["execution_count"] == 3 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "cells did not run: {:?}",
                events.lock()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let nb = read();
        let (c0, c1, c2) = (cell(&nb, 0), cell(&nb, 1), cell(&nb, 2));
        assert_eq!(c0["execution_count"], 1);
        assert_eq!(
            c0["outputs"],
            json!([{ "name": "stdout", "output_type": "stream", "text": ["hi"] }]),
            "the old output is replaced"
        );
        assert_eq!(c1["outputs"][0]["ename"], "ZeroDivisionError");
        assert_eq!(
            c2["outputs"][0]["data"]["application/vnd.plotly.v1+json"]["data"][0]["type"],
            "bar"
        );
        assert_eq!(c2["outputs"][0]["data"]["text/plain"], json!(["Figure()"]));
        assert!(Notebook::parse(&read().to_json()).is_ok());
        // The editor heard every step.
        let evs = events.lock().clone();
        let states: Vec<String> = evs
            .iter()
            .filter(|e| e["kind"] == "cell" && e["key"] == keys[1])
            .map(|e| e["state"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(states.first().map(String::as_str), Some("queued"));
        assert_eq!(states.last().map(String::as_str), Some("error"));
        assert!(
            evs.iter()
                .any(|e| e["kind"] == "status" && e["state"] == "idle")
        );
        assert_eq!(
            call("kernel.status", json!({ "path": "Run.ipynb" })).unwrap()["state"],
            "idle"
        );
        // Clearing outputs, then shutting the kernel down.
        call("kernel.clear", json!({ "path": "Run.ipynb" })).unwrap();
        assert!(read().cells().iter().all(|c| {
            c.get("outputs")
                .is_none_or(|o| o.as_arr().is_some_and(|a| a.is_empty()))
        }));
        assert_eq!(
            call("kernel.shutdown", json!({ "path": "Run.ipynb" })).unwrap()["ok"],
            true
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while !events
            .lock()
            .iter()
            .any(|e| e["kind"] == "status" && e["state"] == "off")
        {
            assert!(
                Instant::now() < deadline,
                "no shutdown: {:?}",
                events.lock().last()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(
            call("kernel.status", json!({ "path": "Run.ipynb" })).unwrap()["state"],
            "off"
        );
        assert!(
            std::fs::read_dir(vault_dir.join(".ox/kernels"))
                .unwrap()
                .next()
                .is_none(),
            "its files are gone"
        );
    }

    #[test]
    fn a_paired_note_runs_with_its_outputs_beside_it() {
        let _one = one_kernel_at_a_time();
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("vault");
        let jupyter = d.path().join("jupyter");
        fake_kernelspec(&jupyter);
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            format!(
                "[plugins.notebook]\nkernel_dirs = [{:?}]\n",
                jupyter.to_string_lossy()
            ),
        )
        .unwrap();
        let note = "---\njupyter: fake\n---\n# Report\n\nSee [[Data]].\n\n```python\nhi\n```\n\n```python\nfig\n```\n";
        std::fs::write(root.join("Report.md"), note).unwrap();
        std::fs::write(root.join("Data.md"), "# Data\n").unwrap();
        let v = Vault::open(&root).unwrap();
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        let side = || {
            Notebook::parse(&std::fs::read_to_string(root.join("_Report.ipynb")).unwrap()).unwrap()
        };
        let wait = |what: &str, f: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(30);
            while !f() {
                assert!(Instant::now() < end, "timed out: {what}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        // Before the first run: the blocks, no sidecar.
        let r = call("note.read", json!({ "path": "Report.md" })).unwrap();
        assert_eq!(r["notebook"]["paired"], "_Report.ipynb");
        assert_eq!(r["notebook"]["sidecar"], "none");
        assert_eq!(r["notebook"]["kernel"]["display_name"], "Fake kernel");
        assert_eq!(r["notebook"]["cells"].as_array().unwrap().len(), 2);
        // Running makes the sidecar and fills it.
        let out = call(
            "kernel.run",
            json!({ "path": "Report.md", "blocks": [0, 1] }),
        )
        .unwrap();
        assert_eq!(out["notebook"]["sidecar"], "ours");
        wait("outputs in the sidecar", &|| {
            root.join("_Report.ipynb").exists()
                && side().code_keys().iter().all(|k| {
                    side().cells().iter().any(|c| {
                        c.get("id").and_then(J::as_str) == Some(k)
                            && c.get("execution_count").and_then(J::as_i64).is_some()
                    })
                })
        });
        let nb = side();
        assert_eq!(nb.paired_to().as_deref(), Some("Report.md"));
        assert!(!nb.tampered(), "sealed after the outputs came in");
        let p =
            call("note.read", json!({ "path": "Report.md" })).unwrap()["notebook"]["cells"].clone();
        assert_eq!(p[0]["outputs"][0]["text"], json!(["hi"]));
        assert_eq!(p[0]["stale"], false);
        // The sidecar is the note's: not in the switcher or search, not a second backlink.
        {
            let idx = v.index();
            assert!(idx.get("_Report.ipynb").unwrap().is_sidecar());
        }
        let files = call("vault.files", json!({})).unwrap();
        let entry = files["files"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == "_Report.ipynb")
            .unwrap()
            .clone();
        assert_eq!(entry["paired_with"], "Report.md");
        let sw = call("switcher.query", json!({ "q": "report" }))
            .unwrap()
            .to_string();
        assert!(!sw.contains("_Report.ipynb"), "{sw}");
        let bl = crate::graph::backlinks(v.root(), &v.index(), &v.link_graph(), "Data.md");
        assert_eq!(
            bl.iter().map(|m| m.path.as_str()).collect::<Vec<_>>(),
            ["Report.md"]
        );
        let s = v.search("Figure()", 10);
        assert_eq!(s.hits.len(), 1);
        assert_eq!(s.hits[0].path, "Report.md");
        assert!(s.hits[0].matches[0].output);
        assert_eq!(
            s.hits[0].matches[0].line, 13,
            "at the block's closing fence"
        );
        // Edited code: its output is from other code now.
        let r = v.read("Report.md").unwrap();
        v.write(
            "Report.md",
            &r.content.replace("\nhi\n", "\nhey\n"),
            Some(&r.hash),
            false,
        )
        .unwrap();
        let p =
            call("note.read", json!({ "path": "Report.md" })).unwrap()["notebook"]["cells"].clone();
        assert_eq!(
            (p[0]["stale"].as_bool(), p[0]["outputs"][0]["text"].clone()),
            (Some(true), json!(["hi"]))
        );
        // The sidecar moves with its note.
        v.rename("Report.md", "Final.md").unwrap();
        assert!(!root.join("_Report.ipynb").exists() && root.join("_Final.ipynb").exists());
        let fin =
            Notebook::parse(&std::fs::read_to_string(root.join("_Final.ipynb")).unwrap()).unwrap();
        assert_eq!(fin.paired_to().as_deref(), Some("Final.md"));
        assert_eq!(
            call("note.read", json!({ "path": "Final.md" })).unwrap()["notebook"]["sidecar"],
            "ours"
        );
        // Changed outside Ox: asked first, then kept as a copy.
        let mut outside = fin.clone();
        let k = outside.code_keys()[1].clone();
        outside.set_outputs(&k, vec![], None);
        std::fs::write(root.join("_Final.ipynb"), outside.to_json()).unwrap();
        let e = call("kernel.run", json!({ "path": "Final.md", "blocks": [0] })).unwrap_err();
        assert_eq!(e.code, "sidecar_changed");
        call(
            "kernel.run",
            json!({ "path": "Final.md", "blocks": [0], "on_changed": "copy" }),
        )
        .unwrap();
        let copy =
            Notebook::parse(&std::fs::read_to_string(root.join("Final (edited).ipynb")).unwrap())
                .unwrap();
        assert_eq!(copy.paired_to(), None, "the copy is a notebook of its own");
        // A notebook of the same name that is not the note's is never overwritten unasked.
        std::fs::write(
            root.join("Other.md"),
            "---\njupyter: fake\n---\n```python\nx\n```\n",
        )
        .unwrap();
        std::fs::write(
            root.join("_Other.ipynb"),
            Notebook::from_markdown("# Mine", "python").to_json(),
        )
        .unwrap();
        v.handle_fs_events([root.join("Other.md"), root.join("_Other.ipynb")]);
        assert_eq!(
            call("note.read", json!({ "path": "Other.md" })).unwrap()["notebook"]["sidecar"],
            "other"
        );
        assert_eq!(
            call("kernel.run", json!({ "path": "Other.md", "blocks": [0] }))
                .unwrap_err()
                .code,
            "sidecar_exists"
        );
        call(
            "kernel.run",
            json!({ "path": "Other.md", "blocks": [0], "on_existing": "replace" }),
        )
        .unwrap();
        assert!(root.join(".trash/_Other.ipynb").exists());
        // Unpairing; trashing a note takes its sidecar.
        call("notebook.unpair", json!({ "path": "_Other.ipynb" })).unwrap();
        assert!(!v.index().get("_Other.ipynb").unwrap().is_sidecar());
        wait("Final's run", &|| {
            v.kernels.status("Final.md")["state"] == "idle"
        });
        v.trash("Final.md").unwrap();
        assert!(!root.join("_Final.ipynb").exists() && root.join(".trash/_Final.ipynb").exists());
        v.kernels.shutdown_all_and_wait(Duration::from_secs(5));
    }

    #[test]
    fn old_sidecars_are_renamed_and_qmd_notes_run_without_jupyter() {
        let _one = one_kernel_at_a_time();
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("vault");
        std::fs::create_dir_all(root.join("Talks")).unwrap();
        let jupyter = d.path().join("jupyter");
        fake_kernelspec(&jupyter);
        std::fs::create_dir_all(root.join(".ox")).unwrap();
        std::fs::write(
            root.join(".ox/config.toml"),
            format!(
                "[plugins.notebook]\nkernel_dirs = [{:?}]\n",
                jupyter.to_string_lossy()
            ),
        )
        .unwrap();
        // A sidecar named as before: `Report.ipynb` beside `Report.md`, saying it is its.
        std::fs::write(
            root.join("Report.md"),
            "---\njupyter: fake\n---\n```python\nhi\n```\n",
        )
        .unwrap();
        let mut old = Notebook::from_markdown("```python\nhi\n```\n", "python");
        old.set_paired("Report.md");
        std::fs::write(root.join("Report.ipynb"), old.to_json()).unwrap();
        // A notebook of its own keeps its name.
        std::fs::write(
            root.join("Mine.ipynb"),
            Notebook::from_markdown("# Mine", "python").to_json(),
        )
        .unwrap();
        // A `.qmd` note with Python cells and no `jupyter:`; one with an engine Ox does not run.
        std::fs::write(
            root.join("Talks/Talk.qmd"),
            "---\ntitle: Talk\n---\n```{mermaid}\ngraph LR\n```\n\n```{python}\n#| label: fig-a\nhi\n```\n\n```{python}\n#| eval: false\nnever\n```\n",
        )
        .unwrap();
        std::fs::write(
            root.join("Talks/Knit.qmd"),
            "---\nengine: knitr\n---\n```{python}\nhi\n```\n",
        )
        .unwrap();
        std::fs::write(root.join("Talks/Plain.md"), "```{python}\nhi\n```\n").unwrap();
        let v = Vault::open(&root).unwrap();
        assert!(!root.join("Report.ipynb").exists() && root.join("_Report.ipynb").exists());
        assert!(root.join("Mine.ipynb").exists() && !root.join("_Mine.ipynb").exists());
        assert!(v.index().get("_Report.ipynb").unwrap().is_sidecar());
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        let r = call("note.read", json!({ "path": "Report.md" })).unwrap();
        assert_eq!(r["notebook"]["sidecar"], "ours");
        let r = call("note.read", json!({ "path": "Talks/Talk.qmd" })).unwrap();
        assert_eq!(r["notebook"]["kernel"]["name"], "fake", "{r}");
        assert_eq!(r["notebook"]["paired"], "Talks/_Talk.ipynb");
        assert_eq!(r["notebook"]["cells"].as_array().unwrap().len(), 2);
        for p in ["Talks/Knit.qmd", "Talks/Plain.md"] {
            let r = call("note.read", json!({ "path": p })).unwrap();
            assert!(r["notebook"].is_null(), "{p} does not run: {r}");
        }
        // `#| eval: false` is not run.
        let out = call(
            "kernel.run",
            json!({ "path": "Talks/Talk.qmd", "blocks": [0, 1] }),
        )
        .unwrap();
        assert_eq!(out["skipped"], 1);
        assert_eq!(out["queued"].as_array().unwrap().len(), 1);
        let end = Instant::now() + Duration::from_secs(30);
        while v.kernels.status("Talks/Talk.qmd")["state"] != "idle" {
            assert!(Instant::now() < end, "timed out");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(root.join("Talks/_Talk.ipynb").exists());
        v.kernels.shutdown_all_and_wait(Duration::from_secs(5));
    }

    #[test]
    fn notebooks_and_notes_convert_with_their_outputs() {
        let d = tempfile::tempdir().unwrap();
        let mut nb = Notebook::from_markdown(
            "---\ntitle: Analysis\n---\n\n# Analysis\n\n```python\n#| label: fig-a\nprint(1)\n```\n",
            "python",
        );
        let key = nb.code_keys()[0].clone();
        nb.set_outputs(
            &key,
            vec![J::from_value(
                &json!({ "output_type": "stream", "name": "stdout", "text": "1\n" }),
            )],
            Some(1),
        );
        std::fs::write(d.path().join("Analysis.ipynb"), nb.to_json()).unwrap();
        std::fs::write(
            d.path().join("Uses.md"),
            "See [[Analysis.ipynb]].\n\n![[Analysis.ipynb#^fig-a]]\n",
        )
        .unwrap();
        let v = Vault::open(d.path()).unwrap();
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        let read = |p: &str| std::fs::read_to_string(d.path().join(p)).unwrap();

        // Notebook → note, its outputs in the sidecar; links follow.
        let r = call("notebook.to_note", json!({ "path": "Analysis.ipynb" })).unwrap();
        assert_eq!(r["path"], "Analysis.md");
        assert!(!d.path().join("Analysis.ipynb").exists());
        let note = read("Analysis.md");
        assert!(
            note.starts_with("---\ntitle: Analysis\njupyter: python3\n---\n")
                && note.contains("# Analysis")
                && note.contains("```python\n#| label: fig-a\nprint(1)\n```"),
            "{note}"
        );
        let side = Notebook::parse(&read("_Analysis.ipynb")).unwrap();
        assert_eq!(side.paired_to().as_deref(), Some("Analysis.md"));
        assert!(v.index().get("_Analysis.ipynb").unwrap().is_sidecar());
        let uses = read("Uses.md");
        assert!(!uses.contains(".ipynb"), "{uses}");
        let cell = call(
            "notebook.cell",
            json!({ "path": "Analysis.md", "label": "fig-a" }),
        )
        .unwrap();
        assert_eq!(cell["outputs"][0]["text"], "1\n", "{cell}");
        assert_eq!(cell["notebook"], "_Analysis.ipynb");
        assert!(
            call(
                "notebook.cell",
                json!({ "path": "Analysis.md", "label": "nope" })
            )
            .unwrap()
            .is_null()
        );
        // Not twice.
        assert!(call("notebook.to_note", json!({ "path": "_Analysis.ipynb" })).is_err());

        // Note → notebook, outputs and all; the sidecar goes to the trash.
        let r = call("notebook.to_notebook", json!({ "path": "Analysis.md" })).unwrap();
        assert_eq!(r["path"], "Analysis.ipynb");
        assert!(!d.path().join("Analysis.md").exists());
        assert!(!d.path().join("_Analysis.ipynb").exists());
        let back = Notebook::parse(&read("Analysis.ipynb")).unwrap();
        assert!(back.paired_to().is_none());
        assert!(
            back.view().text.contains("# Analysis"),
            "{}",
            back.view().text
        );
        let cell = back.labelled_cell("fig-a").unwrap();
        assert_eq!(
            cell.get("outputs").map(J::to_value).unwrap()[0]["name"],
            "stdout"
        );
        // `[[Analysis]]` needs no rewriting: it finds the notebook.
        assert_eq!(
            v.index().resolve("Analysis", "Uses.md").as_deref(),
            Some("Analysis.ipynb")
        );
        // A note that does not run is not a notebook.
        std::fs::write(d.path().join("Plain.md"), "# Plain\n").unwrap();
        v.rescan();
        assert!(call("notebook.to_notebook", json!({ "path": "Plain.md" })).is_err());
    }

    /// With a real Jupyter kernel: `OX_TEST_KERNEL_DIR` (a Jupyter data folder) and
    /// `OX_TEST_KERNEL` (a Python kernel's name, with pandas, matplotlib and plotly).
    /// `cargo test -p ox-core real_kernel -- --ignored`
    #[test]
    #[ignore]
    fn real_kernel() {
        let (Some(dir), Some(name)) = (
            std::env::var_os("OX_TEST_KERNEL_DIR"),
            std::env::var("OX_TEST_KERNEL").ok(),
        ) else {
            panic!("set OX_TEST_KERNEL_DIR and OX_TEST_KERNEL");
        };
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join(".ox")).unwrap();
        std::fs::write(
            d.path().join(".ox/config.toml"),
            format!(
                "[plugins.notebook]\nkernel_dirs = [{:?}]\n",
                dir.to_string_lossy()
            ),
        )
        .unwrap();
        let code = [
            "import time, sys\nfor i in range(3):\n    print(f'step {i}', end='\\r', flush=True)\n    time.sleep(0.05)\nprint('done')\nprint('oops', file=sys.stderr)",
            "import pandas as pd\ndf = pd.DataFrame({'site': ['Kraków', 'Gdańsk'], 'growth': [1.5, 2.1]})\ndf",
            "import matplotlib\nmatplotlib.use('module://matplotlib_inline.backend_inline')\nimport matplotlib.pyplot as plt\nplt.plot([1, 2, 3])\nplt.show()",
            "import plotly.express as px\npx.bar(df, x='site', y='growth')",
            "from IPython.display import clear_output\nprint('first')\nclear_output()\nprint('second')",
            "1/0",
        ];
        let md: String = code
            .iter()
            .map(|c| format!("```python\n{c}\n```\n\n"))
            .collect();
        let mut nb = Notebook::from_markdown(&md, "python");
        nb.set_kernelspec(&name, "Python 3", "python");
        std::fs::write(d.path().join("Real.ipynb"), nb.to_json()).unwrap();
        let v = Vault::open(d.path()).unwrap();
        let call = |m: &str, p: Value| crate::rpc::dispatch(&v, m, p);
        let keys = nb.code_keys();
        call("kernel.run", json!({ "path": "Real.ipynb", "keys": keys })).unwrap();
        let read = || {
            Notebook::parse(&std::fs::read_to_string(d.path().join("Real.ipynb")).unwrap()).unwrap()
        };
        let code_cells = |nb: &Notebook| {
            nb.cells()
                .iter()
                .filter(|c| c.get("cell_type").and_then(J::as_str) == Some("code"))
                .map(J::to_value)
                .collect::<Vec<_>>()
        };
        let deadline = Instant::now() + Duration::from_secs(90);
        while code_cells(&read())[5]["outputs"]
            .as_array()
            .is_none_or(|a| a.is_empty())
        {
            assert!(
                Instant::now() < deadline,
                "timed out: {:#}",
                read().to_json()
            );
            std::thread::sleep(Duration::from_millis(200));
        }
        let cells = code_cells(&read());
        // A carriage return starts the line again, as Jupyter shows it.
        assert_eq!(
            cells[0]["outputs"][0]["text"],
            json!(["done\n"]),
            "{:#}",
            cells[0]
        );
        assert_eq!(cells[0]["outputs"][1]["name"], "stderr");
        assert!(
            cells[1]["outputs"][0]["data"]["text/html"]
                .to_string()
                .contains("dataframe"),
            "{:#}",
            cells[1]
        );
        assert!(
            cells[2]["outputs"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["data"]["image/png"].is_string()),
            "{:#}",
            cells[2]
        );
        assert!(
            cells[3]["outputs"][0]["data"]["application/vnd.plotly.v1+json"]["data"].is_array(),
            "{:#}",
            cells[3]
        );
        assert_eq!(
            cells[4]["outputs"],
            json!([{ "name": "stdout", "output_type": "stream", "text": ["second\n"] }])
        );
        assert_eq!(cells[5]["outputs"][0]["ename"], "ZeroDivisionError");
        // Interrupting a cell that sleeps.
        let mut nb = read();
        let mut md2 = String::new();
        md2.push_str("```python\nimport time\ntime.sleep(30)\n```\n");
        let n2 = Notebook::from_markdown(&md2, "python");
        let k2 = n2.code_keys()[0].clone();
        nb.root.set("cells", J::Arr(n2.cells().to_vec()));
        std::fs::write(d.path().join("Real.ipynb"), nb.to_json()).unwrap();
        call("kernel.run", json!({ "path": "Real.ipynb", "keys": [k2] })).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        assert_eq!(
            call("kernel.interrupt", json!({ "path": "Real.ipynb" })).unwrap()["ok"],
            true
        );
        let deadline = Instant::now() + Duration::from_secs(10);
        while code_cells(&read())[0]["outputs"]
            .as_array()
            .is_none_or(|a| a.is_empty())
        {
            assert!(Instant::now() < deadline, "not interrupted");
            std::thread::sleep(Duration::from_millis(100));
        }
        assert_eq!(
            code_cells(&read())[0]["outputs"][0]["ename"],
            "KeyboardInterrupt"
        );
        call("kernel.shutdown", json!({ "path": "Real.ipynb" })).unwrap();
    }

    #[test]
    fn outputs_in_nbformat() {
        use jupyter_protocol::{DisplayData, ErrorOutput, Media, MediaType};
        let mut text = String::new();
        append_stream(&mut text, "a 10%\r");
        append_stream(&mut text, "a 100%\nrows\r");
        assert_eq!(
            text, "a 100%\nrows\r",
            "ended lines are settled; the last keeps its \\r"
        );
        let s = Out::Stream {
            name: "stdout".into(),
            text,
        };
        assert_eq!(
            s.to_j(),
            J::Obj(vec![
                ("name".into(), J::Str("stdout".into())),
                ("output_type".into(), J::Str("stream".into())),
                ("text".into(), line_list("a 100%\nrows")),
            ])
        );
        let d = DisplayData::new(Media::new(vec![
            MediaType::Plain("<Figure>".into()),
            MediaType::Html("<b>x</b>\n<i>y</i>".into()),
        ]));
        let (j, id) = data_output(&JupyterMessageContent::DisplayData(d)).unwrap();
        assert_eq!(id, None);
        let v = j.to_value();
        assert_eq!(v["output_type"], "display_data");
        assert_eq!(v["data"]["text/html"], json!(["<b>x</b>\n", "<i>y</i>"]));
        assert_eq!(v["data"]["text/plain"], json!(["<Figure>"]));
        let keys: Vec<String> = match &j {
            J::Obj(m) => m.iter().map(|(k, _)| k.clone()).collect(),
            _ => vec![],
        };
        assert_eq!(
            keys,
            ["data", "metadata", "output_type"],
            "keys in Jupyter's order"
        );
        let e = ErrorOutput {
            ename: "ZeroDivisionError".into(),
            evalue: "division by zero".into(),
            traceback: vec!["\u{1b}[0;31mZeroDivisionError\u{1b}[0m".into()],
        };
        let (j, _) = data_output(&JupyterMessageContent::ErrorOutput(e)).unwrap();
        assert_eq!(
            j.to_value()["traceback"][0],
            "\u{1b}[0;31mZeroDivisionError\u{1b}[0m"
        );
    }
}
