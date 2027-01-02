//! SSH for libgit2, over russh (on ring, as rustls is), so the library needs neither OpenSSL nor
//! libssh2 and works the same on Android (P27). The key is this device's own, made here and kept
//! with the list of servers the user has accepted in a folder outside every vault. A server not
//! on the list, or whose key has changed, is refused before anything is sent to it.
//!
//! libgit2 calls the transport from plain threads; the connection lives on a small runtime of
//! its own, and every step waits for it with a time limit and can be cancelled.

use super::{Creds, Problem};
use git2::transport::{Service, SmartSubtransport, SmartSubtransportStream, Transport};
use parking_lot::Mutex;
use russh::client::{self, Handle};
use russh::keys::known_hosts::{check_known_hosts_path, learn_known_hosts_path};
use russh::keys::{
    Algorithm, HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKey, PublicKeyOrCertificate,
    ssh_key::LineEnding,
};
use russh::{ChannelMsg, ChannelReadHalf, ChannelWriteHalf};
use std::cell::RefCell;
use std::future::Future;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, LazyLock, Once};
use std::time::{Duration, Instant};

const CONNECT: Duration = Duration::from_secs(20);
/// The longest silence from a server that is packing or checking objects.
const SILENCE: Duration = Duration::from_secs(180);

static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("ox-ssh")
        .enable_all()
        .build()
        .expect("a runtime for SSH")
});

#[derive(Clone, Default)]
struct Context {
    dir: Option<PathBuf>,
    cancel: Option<Arc<AtomicBool>>,
}

thread_local! {
    /// The key's folder for this thread's clone, fetch or push (as `http::CREDS`).
    static CONTEXT: RefCell<Context> = RefCell::default();
    /// Why this thread's last connection failed: libgit2 passes on only a message.
    static PROBLEM: RefCell<Option<Problem>> = const { RefCell::new(None) };
}

pub(crate) fn set_credentials(c: &Creds) {
    CONTEXT.with(|x| {
        *x.borrow_mut() = Context {
            dir: c.ssh_dir.clone(),
            cancel: c.cancel.clone(),
        }
    });
    PROBLEM.with(|p| p.borrow_mut().take());
}

/// What went wrong over SSH in this thread's last clone, fetch or push, if anything did.
pub(crate) fn take_problem() -> Option<Problem> {
    PROBLEM.with(|p| p.borrow_mut().take())
}

/// Use this transport for SSH remotes (once per process). libgit2 looks up `ssh://` for the
/// short form (`git@host:path`) too.
pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for scheme in ["ssh", "ssh+git", "git+ssh"] {
            // SAFETY: called once, before any remote is used from this process's libgit2.
            let r = unsafe {
                git2::transport::register(scheme, |remote| Transport::smart(remote, false, Ssh))
            };
            if let Err(e) = r {
                eprintln!("ox: git over {scheme} is unavailable: {e}");
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Addresses

/// Where an SSH remote is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Remote {
    pub user: String,
    pub host: String,
    pub port: u16,
    pub path: String,
}

impl Remote {
    /// The server, as messages name it.
    pub fn server(&self) -> String {
        if self.port == 22 {
            self.host.clone()
        } else {
            format!("{}:{}", self.host, self.port)
        }
    }
}

/// `ssh://[user@]host[:port]/path`, or Git's short form, `[user@]host:path`. None: not SSH.
pub(crate) fn parse_url(url: &str) -> Option<Remote> {
    let url = url.trim();
    let (login, port, path) = match url.split_once("://") {
        Some((scheme, rest)) => {
            if !["ssh", "ssh+git", "git+ssh"].contains(&scheme.to_ascii_lowercase().as_str()) {
                return None;
            }
            let (server, path) = rest.split_once('/')?;
            // After an IPv6 address's brackets, if any.
            let from = server.rfind(']').unwrap_or(0);
            let (login, port) = match server[from..].rfind(':') {
                Some(i) => (&server[..from + i], server[from + i + 1..].parse().ok()?),
                None => (server, 22),
            };
            // `/~/notes` is under the user's home folder, as Git reads it.
            let path = if path.starts_with('~') {
                path.to_string()
            } else {
                format!("/{path}")
            };
            (login, port, path)
        }
        None => {
            let (login, path) = url.split_once(':')?;
            if login.contains('/') {
                return None;
            }
            (login, 22, path.to_string())
        }
    };
    let (user, host) = login.rsplit_once('@').unwrap_or(("git", login));
    // A password in the address is never used.
    let user = user.split(':').next().unwrap_or("git");
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let bad = |s: &str| s.is_empty() || s.chars().any(|c| c.is_whitespace() || c.is_control());
    if bad(user) || bad(host) || path.trim_matches('/').is_empty() || path.contains('\0') {
        return None;
    }
    Some(Remote {
        user: user.to_string(),
        host: host.to_ascii_lowercase(),
        port,
        path,
    })
}

fn quoted(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''").replace('!', r"'\!'"))
}

// ---------------------------------------------------------------------------------------------
// This device's key, and the servers it knows

fn key_file(dir: &Path) -> PathBuf {
    dir.join("id_ed25519")
}

fn hosts_file(dir: &Path) -> PathBuf {
    dir.join("known_hosts")
}

fn key_problem(e: impl std::fmt::Display) -> Problem {
    Problem::new("ssh_key", format!("This device's SSH key: {e}"))
}

/// A file only this user may read, which must not be there yet.
fn write_private(file: &Path, text: &[u8]) -> io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(file)?.write_all(text)
}

/// This device's public key, as a Git host takes it. The key is made the first time; one that is
/// there is never replaced.
pub(crate) fn public_key(dir: &Path) -> Result<String, Problem> {
    static MAKING: Mutex<()> = Mutex::new(());
    let _one = MAKING.lock();
    let file = key_file(dir);
    if !file.exists() {
        std::fs::create_dir_all(dir).map_err(key_problem)?;
        let mut key = PrivateKey::random(&mut russh::keys::key::safe_rng(), Algorithm::Ed25519)
            .map_err(key_problem)?;
        key.set_comment("Ox");
        let text = key.to_openssh(LineEnding::LF).map_err(key_problem)?;
        write_private(&file, text.as_bytes()).map_err(key_problem)?;
    }
    load_key(dir)?
        .public_key()
        .to_openssh()
        .map_err(key_problem)
}

fn load_key(dir: &Path) -> Result<PrivateKey, Problem> {
    let text = std::fs::read_to_string(key_file(dir)).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            Problem::new(
                "ssh_key",
                "This device has no SSH key yet: make one (git:ssh) and add it at the Git host",
            )
        } else {
            key_problem(e)
        }
    })?;
    PrivateKey::from_openssh(text).map_err(key_problem)
}

fn fingerprint(key: &PublicKey) -> String {
    key.fingerprint(HashAlg::Sha256).to_string()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Known {
    Yes,
    New,
    Changed,
}

fn known(dir: &Path, r: &Remote, key: &PublicKey) -> Result<Known, Problem> {
    match check_known_hosts_path(&r.host, r.port, key, hosts_file(dir)) {
        Ok(true) => Ok(Known::Yes),
        Ok(false) => Ok(Known::New),
        Err(russh::keys::Error::KeyChanged { .. }) => Ok(Known::Changed),
        // A list that cannot be read must not count as an empty one.
        Err(e) => Err(Problem::new(
            "ssh_host",
            format!("The list of SSH servers Ox knows could not be read: {e}"),
        )),
    }
}

fn changed(r: &Remote, key: &PublicKey) -> Problem {
    Problem::new(
        "ssh_host_changed",
        format!(
            "{} does not have the SSH key it had before (it now shows {}). Something may be \
             between you and the server, so Ox does not connect. If the server's key was really \
             replaced, make this device forget the server first (git:ssh)",
            r.server(),
            fingerprint(key)
        ),
    )
}

/// The key a server shows, asked for without logging in.
pub(crate) fn server_key(dir: &Path, r: &Remote) -> Result<(PublicKey, Known), Problem> {
    let check = Check::new(None, r);
    let (seen, problem) = (check.seen.clone(), check.problem.clone());
    let to = r.clone();
    let result = wait(CONNECT, None, async move { open(&to, check).await })?;
    let Some(key) = seen.lock().take() else {
        return Err(problem
            .lock()
            .take()
            .unwrap_or_else(|| unreachable(r, result.err())));
    };
    let k = known(dir, r, &key)?;
    Ok((key, k))
}

/// Accept a server, if it still shows the key with the fingerprint the user has seen.
pub(crate) fn trust(dir: &Path, r: &Remote, seen: &str) -> Result<(), Problem> {
    let (key, k) = server_key(dir, r)?;
    match k {
        Known::Yes => Ok(()),
        Known::Changed => Err(changed(r, &key)),
        Known::New if fingerprint(&key) != seen => Err(Problem::new(
            "ssh_host",
            format!(
                "{} now shows another key ({}): check it again",
                r.server(),
                fingerprint(&key)
            ),
        )),
        Known::New => {
            std::fs::create_dir_all(dir).map_err(key_problem)?;
            learn_known_hosts_path(&r.host, r.port, &key, hosts_file(dir)).map_err(|e| {
                Problem::new("ssh_host", format!("The server could not be noted: {e}"))
            })
        }
    }
}

/// Take a server off the list, so that it is asked about again.
pub(crate) fn forget(dir: &Path, r: &Remote) -> Result<(), Problem> {
    let name = if r.port == 22 {
        r.host.clone()
    } else {
        format!("[{}]:{}", r.host, r.port)
    };
    let file = hosts_file(dir);
    let Ok(text) = std::fs::read_to_string(&file) else {
        return Ok(());
    };
    let kept: String = text
        .split_inclusive('\n')
        .filter(|l| l.split(' ').next() != Some(name.as_str()))
        .collect();
    std::fs::write(&file, kept).map_err(|e| {
        Problem::new(
            "ssh_host",
            format!("The server could not be forgotten: {e}"),
        )
    })
}

/// What `setup.ssh_server` answers.
pub(crate) fn describe(r: &Remote, key: &PublicKey, k: Known) -> serde_json::Value {
    serde_json::json!({
        "server": r.server(),
        "fingerprint": fingerprint(key),
        "state": match k { Known::Yes => "known", Known::New => "new", Known::Changed => "changed" },
    })
}

// ---------------------------------------------------------------------------------------------
// The connection

/// Checks the server's key before anything else is said.
struct Check {
    /// Where the known servers are; None: only look at the key, and go no further.
    dir: Option<PathBuf>,
    remote: Remote,
    seen: Arc<Mutex<Option<PublicKey>>>,
    problem: Arc<Mutex<Option<Problem>>>,
}

impl Check {
    fn new(dir: Option<PathBuf>, r: &Remote) -> Check {
        Check {
            dir,
            remote: r.clone(),
            seen: Arc::default(),
            problem: Arc::default(),
        }
    }
}

impl client::Handler for Check {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = key else {
            return Ok(false);
        };
        *self.seen.lock() = Some(key.clone());
        let Some(dir) = &self.dir else {
            return Ok(false);
        };
        let problem = match known(dir, &self.remote, key) {
            Ok(Known::Yes) => return Ok(true),
            Ok(Known::New) => Problem::new(
                "ssh_host_new",
                format!(
                    "Ox does not know the SSH server {} yet ({}): check it and accept it first (git:ssh)",
                    self.remote.server(),
                    fingerprint(key)
                ),
            ),
            Ok(Known::Changed) => changed(&self.remote, key),
            Err(p) => p,
        };
        *self.problem.lock() = Some(problem);
        Ok(false)
    }
}

async fn open(r: &Remote, check: Check) -> Result<Handle<Check>, russh::Error> {
    let mut config = client::Config::default();
    config.nodelay = true;
    config.keepalive_interval = Some(Duration::from_secs(20));
    client::connect(Arc::new(config), (r.host.as_str(), r.port), check).await
}

fn unreachable(r: &Remote, e: Option<russh::Error>) -> Problem {
    let why = match e {
        Some(russh::Error::NoCommonAlgo { .. }) => {
            return Problem::new(
                "network",
                format!(
                    "{} has no SSH key or cipher Ox can use (it needs an Ed25519 host key, not only RSA): use the repository's https:// address",
                    r.server()
                ),
            );
        }
        Some(e) => e.to_string(),
        None => "the connection closed".into(),
    };
    Problem::new("network", format!("Could not reach {}: {why}", r.server()))
}

/// Run `f` on the SSH runtime and wait for it here.
fn wait<T: Send + 'static>(
    limit: Duration,
    cancel: Option<&AtomicBool>,
    f: impl Future<Output = T> + Send + 'static,
) -> Result<T, Problem> {
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    let task = RUNTIME.spawn(async move {
        let _ = tx.send(f.await);
    });
    let started = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(v) => return Ok(v),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Problem::new("network", "the SSH connection broke off"));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            task.abort();
            return Err(Problem::new("cancelled", "Cancelled"));
        }
        if started.elapsed() > limit {
            task.abort();
            return Err(Problem::new(
                "timeout",
                format!("The SSH server did not answer for {} s", limit.as_secs()),
            ));
        }
    }
}

type Writer = ChannelWriteHalf<client::Msg>;

/// One Git command on the server, as libgit2 reads and writes it.
struct Stream {
    /// Keeps the connection open.
    _session: Handle<Check>,
    reader: Arc<tokio::sync::Mutex<ChannelReadHalf>>,
    writer: Arc<Writer>,
    cancel: Option<Arc<AtomicBool>>,
    /// What has arrived and not been read yet.
    buffer: Vec<u8>,
    at: usize,
    any: bool,
    said: Vec<u8>,
    ended: bool,
    server: String,
}

fn connect(r: &Remote, program: &str) -> Result<Stream, Problem> {
    let cx = CONTEXT.with(|c| c.borrow().clone());
    let dir = cx.dir.ok_or_else(|| {
        Problem::new(
            "ssh_key",
            "This device has no folder for an SSH key (set HOME)",
        )
    })?;
    let key = load_key(&dir)?;
    let check = Check::new(Some(dir), r);
    let problem = check.problem.clone();
    let to = r.clone();
    let cancel = cx.cancel.as_deref();
    let mut session =
        wait(CONNECT, cancel, async move { open(&to, check).await })?.map_err(|e| {
            problem
                .lock()
                .take()
                .unwrap_or_else(|| unreachable(r, Some(e)))
        })?;

    let user = r.user.clone();
    let command = format!("{program} {}", quoted(&r.path));
    let opened = wait(CONNECT, cancel, async move {
        let key = PrivateKeyWithHashAlg::new(Arc::new(key), None);
        if !session.authenticate_publickey(user, key).await?.success() {
            return Ok(None);
        }
        let channel = session.channel_open_session().await?;
        channel.exec(true, command).await?;
        Ok::<_, russh::Error>(Some((session, channel.split())))
    })?
    .map_err(|e| unreachable(r, Some(e)))?;
    let Some((session, (reader, writer))) = opened else {
        return Err(Problem::new(
            "auth",
            format!(
                "{} does not accept this device's SSH key for {}: add the public key at the Git host, to your account or as a deploy key that may write (git:ssh shows it)",
                r.server(),
                r.user
            ),
        ));
    };
    Ok(Stream {
        _session: session,
        reader: Arc::new(tokio::sync::Mutex::new(reader)),
        writer: Arc::new(writer),
        cancel: cx.cancel,
        buffer: vec![],
        at: 0,
        any: false,
        said: vec![],
        ended: false,
        server: r.server(),
    })
}

/// Keep the problem for `take_problem`, and give libgit2 its message.
fn note(p: Problem) -> io::Error {
    let m = p.message.clone();
    PROBLEM.with(|x| {
        x.borrow_mut().get_or_insert(p);
    });
    io::Error::other(m)
}

impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.at == self.buffer.len() && !self.ended {
            let reader = self.reader.clone();
            let msg = wait(SILENCE, self.cancel.as_deref(), async move {
                reader.lock().await.wait().await
            })
            .map_err(note)?;
            match msg {
                Some(ChannelMsg::Data { data }) => {
                    self.any |= !data.is_empty();
                    self.buffer = data.to_vec();
                    self.at = 0;
                }
                Some(ChannelMsg::ExtendedData { data, .. }) if self.said.len() < 8192 => {
                    self.said.extend_from_slice(&data);
                }
                Some(ChannelMsg::Close) | None => self.ended = true,
                Some(_) => {}
            }
        }
        if self.at == self.buffer.len() && !self.any {
            // The server ran nothing: what it said instead is why.
            let said = String::from_utf8_lossy(&self.said);
            let said: Vec<&str> = said
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect();
            return Err(note(Problem::new(
                "repository",
                format!(
                    "{} has no such repository for this device's key{}",
                    self.server,
                    if said.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", said.join(" "))
                    }
                ),
            )));
        }
        let n = out.len().min(self.buffer.len() - self.at);
        out[..n].copy_from_slice(&self.buffer[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

impl Write for Stream {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let (writer, bytes) = (self.writer.clone(), data.to_vec());
        wait(SILENCE, self.cancel.as_deref(), async move {
            writer.data_bytes(bytes).await
        })
        .map_err(note)?
        .map_err(|e| {
            note(Problem::new(
                "network",
                format!("{} closed the connection: {e}", self.server),
            ))
        })?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

struct Ssh;

impl SmartSubtransport for Ssh {
    fn action(
        &self,
        url: &str,
        action: Service,
    ) -> Result<Box<dyn SmartSubtransportStream>, git2::Error> {
        let program = match action {
            Service::UploadPackLs | Service::UploadPack => "git-upload-pack",
            Service::ReceivePackLs | Service::ReceivePack => "git-receive-pack",
        };
        let stream = parse_url(url)
            .ok_or_else(|| Problem::new("bad_address", format!("{url} is not an SSH address")))
            .and_then(|r| connect(&r, program))
            .map_err(|p| git2::Error::from_str(&note(p).to_string()))?;
        Ok(Box::new(stream))
    }

    fn close(&self) -> Result<(), git2::Error> {
        Ok(())
    }
}
