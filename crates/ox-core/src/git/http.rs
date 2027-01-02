//! Git's smart HTTP protocol for libgit2, over ureq (rustls), so the library needs neither
//! OpenSSL nor libssh2 and works the same on Android. Pushes and fetches send the user name and
//! personal access token from the plugin's settings as HTTP Basic credentials.

use super::Creds;
use base64::Engine;
use git2::transport::{Service, SmartSubtransport, SmartSubtransportStream, Transport};
use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::sync::Once;
use std::time::Duration;

thread_local! {
    /// The credentials for this thread's fetch or push: libgit2 calls the transport on the
    /// thread that asked it to fetch or push.
    static CREDS: RefCell<Option<(String, String)>> = const { RefCell::new(None) };
    /// Whether it is a clone, which may take long and can be cancelled as it goes.
    static CLONING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The credentials the next fetch or push on this thread sends (none without a token).
pub(crate) fn set_credentials(c: &Creds) {
    let creds = (!c.token.is_empty()).then(|| {
        let user = if c.username.is_empty() {
            "git"
        } else {
            &c.username
        };
        (user.to_string(), c.token.clone())
    });
    CREDS.with(|cell| *cell.borrow_mut() = creds);
    CLONING.set(c.cancel.is_some());
}

/// Use this transport for http:// and https:// remotes (once per process).
pub(crate) fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        for scheme in ["https", "http"] {
            // SAFETY: called once, before any remote is used from this process's libgit2.
            let r = unsafe {
                git2::transport::register(scheme, |remote| Transport::smart(remote, true, Http))
            };
            if let Err(e) = r {
                eprintln!("ox: git over {scheme} is unavailable: {e}");
            }
        }
    });
}

struct Http;

impl SmartSubtransport for Http {
    fn action(
        &self,
        url: &str,
        action: Service,
    ) -> Result<Box<dyn SmartSubtransportStream>, git2::Error> {
        let (method, path, content_type) = match action {
            Service::UploadPackLs => ("GET", "/info/refs?service=git-upload-pack", None),
            Service::UploadPack => (
                "POST",
                "/git-upload-pack",
                Some("application/x-git-upload-pack-request"),
            ),
            Service::ReceivePackLs => ("GET", "/info/refs?service=git-receive-pack", None),
            Service::ReceivePack => (
                "POST",
                "/git-receive-pack",
                Some("application/x-git-receive-pack-request"),
            ),
        };
        Ok(Box::new(Stream {
            url: format!("{}{path}", url.trim_end_matches('/')),
            method,
            content_type,
            body: vec![],
            reader: None,
        }))
    }

    fn close(&self) -> Result<(), git2::Error> {
        Ok(())
    }
}

/// One request: what libgit2 writes is the body, sent at the first read.
struct Stream {
    url: String,
    method: &'static str,
    content_type: Option<&'static str>,
    body: Vec<u8>,
    reader: Option<Box<dyn Read + Send>>,
}

impl Stream {
    fn execute(&mut self) -> io::Result<()> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(if CLONING.get() {
                4 * 3600
            } else {
                600
            })))
            .user_agent("git/2.0 (Ox)")
            .build()
            .into();
        let auth = CREDS.with(|cell| cell.borrow().clone()).map(|(u, t)| {
            format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{u}:{t}"))
            )
        });
        let result = if self.method == "GET" {
            let mut req = agent.get(&self.url);
            if let Some(a) = &auth {
                req = req.header("Authorization", a);
            }
            req.call()
        } else {
            let mut req = agent.post(&self.url).header(
                "Content-Type",
                self.content_type.unwrap_or("application/octet-stream"),
            );
            if let Some(a) = &auth {
                req = req.header("Authorization", a);
            }
            req.send(&self.body[..])
        };
        let resp =
            result.map_err(|e| io::Error::other(format!("could not reach {}: {e}", self.url)))?;
        match resp.status().as_u16() {
            200 => {}
            401 | 403 => {
                return Err(io::Error::other(if auth.is_some() {
                    format!(
                        "authentication failed at {} (HTTP {})",
                        self.url,
                        resp.status().as_u16()
                    )
                } else {
                    format!(
                        "authentication required at {}: set a token in the Git plugin's options",
                        self.url
                    )
                }));
            }
            404 => {
                return Err(io::Error::other(format!(
                    "no repository at {} (HTTP 404)",
                    self.url
                )));
            }
            s => return Err(io::Error::other(format!("HTTP {s} from {}", self.url))),
        }
        self.reader = Some(Box::new(
            resp.into_body().into_with_config().limit(u64::MAX).reader(),
        ));
        Ok(())
    }
}

impl Read for Stream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.reader.is_none() {
            self.execute()?;
        }
        self.reader.as_mut().expect("made above").read(buf)
    }
}

impl Write for Stream {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.body.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
