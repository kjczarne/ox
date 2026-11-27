//! Terminal sessions (OX-38): a shell on a pseudo-terminal in the vault folder, so Claude Code
//! can run inside Ox. Output goes to the editor as `term` events (base64) and is kept in a
//! scrollback buffer, so a reloaded window can re-attach to a session that is still running.

use crate::vault::Event;
use base64::Engine;
use parking_lot::{Mutex, RwLock};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Scrollback kept per session for re-attaching.
const BUFFER: usize = 512 * 1024;

pub type Emit = Arc<dyn Fn(Event) + Send + Sync>;

struct Session {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    buffer: Mutex<VecDeque<u8>>,
    alive: AtomicBool,
    title: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.lock().kill();
    }
}

#[derive(Default)]
pub struct Terminals {
    sessions: Mutex<HashMap<u64, Arc<Session>>>,
    next: AtomicU64,
    emit: RwLock<Option<Emit>>,
}

#[derive(Serialize, Debug)]
pub struct SessionInfo {
    pub id: u64,
    pub alive: bool,
    pub title: String,
}

fn size(cols: u16, rows: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 1000),
        cols: cols.clamp(2, 1000),
        pixel_width: 0,
        pixel_height: 0,
    }
}

/// The user's shell.
pub fn default_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if Path::new("/bin/bash").exists() {
                "/bin/bash".into()
            } else {
                "/bin/sh".into()
            }
        })
}

impl Terminals {
    /// Where output events go (set by the vault).
    pub fn set_emitter(&self, emit: Emit) {
        *self.emit.write() = Some(emit);
    }

    /// Start a shell in `cwd`. `run` is typed into it once it starts (e.g. `claude`).
    pub fn open(
        &self,
        cwd: &Path,
        cols: u16,
        rows: u16,
        shell: Option<&str>,
        run: Option<&str>,
        title: &str,
    ) -> Result<u64, String> {
        let pty = native_pty_system();
        let pair = pty.openpty(size(cols, rows)).map_err(|e| e.to_string())?;
        let shell = shell
            .filter(|s| !s.trim().is_empty())
            .map(str::to_string)
            .unwrap_or_else(default_shell);
        let mut parts = shell.split_whitespace();
        let mut cmd = CommandBuilder::new(parts.next().unwrap_or("/bin/sh"));
        for a in parts {
            cmd.arg(a);
        }
        cmd.cwd(cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        cmd.env("OX_VAULT", cwd.as_os_str());
        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| format!("could not start {shell}: {e}"))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let id = self.next.fetch_add(1, Ordering::SeqCst) + 1;
        let session = Arc::new(Session {
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            child: Mutex::new(child),
            buffer: Mutex::new(VecDeque::new()),
            alive: AtomicBool::new(true),
            title: title.to_string(),
        });
        self.sessions.lock().insert(id, session.clone());
        let emit = self.emit.read().clone();
        let weak = Arc::downgrade(&session);
        // A command to type once the shell has printed something (its prompt), so it is not
        // echoed before the prompt.
        let mut run = run
            .filter(|r| !r.trim().is_empty())
            .map(|r| format!("{r}\r"));
        std::thread::Builder::new()
            .name(format!("ox-term-{id}"))
            .spawn(move || {
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    let n = match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    let Some(s) = weak.upgrade() else { break };
                    if let Some(r) = run.take() {
                        let s2 = s.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                            let _ = s2.writer.lock().write_all(r.as_bytes());
                        });
                    }
                    {
                        let mut b = s.buffer.lock();
                        b.extend(&buf[..n]);
                        let over = b.len().saturating_sub(BUFFER);
                        b.drain(..over);
                    }
                    if let Some(emit) = &emit {
                        emit(Event::Term {
                            id,
                            data: base64::engine::general_purpose::STANDARD.encode(&buf[..n]),
                        });
                    }
                }
                let code = weak.upgrade().and_then(|s| {
                    s.alive.store(false, Ordering::SeqCst);
                    let st = s.child.lock().wait().ok();
                    st.map(|st| st.exit_code())
                });
                if let Some(emit) = &emit {
                    emit(Event::TermExit { id, code });
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    fn get(&self, id: u64) -> Result<Arc<Session>, String> {
        self.sessions
            .lock()
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("no terminal {id}"))
    }

    pub fn write(&self, id: u64, data: &[u8]) -> Result<(), String> {
        let s = self.get(id)?;
        let mut w = s.writer.lock();
        w.write_all(data)
            .and_then(|_| w.flush())
            .map_err(|e| e.to_string())
    }

    pub fn resize(&self, id: u64, cols: u16, rows: u16) -> Result<(), String> {
        self.get(id)?
            .master
            .lock()
            .resize(size(cols, rows))
            .map_err(|e| e.to_string())
    }

    /// The scrollback (base64) and whether the shell still runs.
    pub fn attach(&self, id: u64) -> Result<(String, bool), String> {
        let s = self.get(id)?;
        let b = s.buffer.lock();
        let (a, c) = b.as_slices();
        let mut bytes = Vec::with_capacity(b.len());
        bytes.extend_from_slice(a);
        bytes.extend_from_slice(c);
        Ok((
            base64::engine::general_purpose::STANDARD.encode(bytes),
            s.alive.load(Ordering::SeqCst),
        ))
    }

    /// End a session (the shell is killed).
    pub fn close(&self, id: u64) -> bool {
        self.sessions.lock().remove(&id).is_some()
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        let mut v: Vec<SessionInfo> = self
            .sessions
            .lock()
            .iter()
            .map(|(id, s)| SessionInfo {
                id: *id,
                alive: s.alive.load(Ordering::SeqCst),
                title: s.title.clone(),
            })
            .collect();
        v.sort_by_key(|s| s.id);
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn runs_a_shell_and_reports_output_and_exit() {
        let dir = tempfile::tempdir().unwrap();
        let t = Terminals::default();
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let ev = events.clone();
        t.set_emitter(Arc::new(move |e| ev.lock().push(e)));
        let id = t
            .open(
                dir.path(),
                80,
                24,
                Some("/bin/sh"),
                Some("echo ox-$((40+2)); pwd"),
                "test",
            )
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let out = loop {
            let (b64, _) = t.attach(id).unwrap();
            let text = String::from_utf8_lossy(
                &base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .unwrap(),
            )
            .into_owned();
            if text.contains("ox-42")
                && text.contains(dir.path().file_name().unwrap().to_str().unwrap())
            {
                break text;
            }
            assert!(Instant::now() < deadline, "no output: {text:?}");
            std::thread::sleep(Duration::from_millis(50));
        };
        assert!(out.contains("ox-42"));
        t.resize(id, 100, 30).unwrap();
        t.write(id, b"exit 3\r").unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if events
                .lock()
                .iter()
                .any(|e| matches!(e, Event::TermExit { id: i, code: Some(3) } if *i == id))
            {
                break;
            }
            assert!(Instant::now() < deadline, "no exit event");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            events
                .lock()
                .iter()
                .any(|e| matches!(e, Event::Term { .. }))
        );
        assert!(!t.list()[0].alive);
        assert!(t.close(id));
        assert!(t.write(id, b"x").is_err());
    }
}
