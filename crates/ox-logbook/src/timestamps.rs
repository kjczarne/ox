//! Trusted timestamps for sealed entries (OX-164): RFC 3161 requests and tokens.
//!
//! Sealing an entry asks a timestamp authority (`[timestamps] authorities`) for a token over
//! the SHA-256 of the entry's bytes; the DER-encoded response is kept at
//! `.logbook/timestamps/<ID>.tsr`, written once. The authorities' CA certificates are kept
//! beside the tokens (`.logbook/timestamps/<name>.pem`), written once too, so tokens can be
//! checked offline for as long as the logbook lasts, whatever becomes of the authority.
//!
//! What is checked here, with no dependency but `sha2`: that a token is a granted response
//! whose content is a `TSTInfo` over this entry's SHA-256, and whose signer's `messageDigest`
//! is the digest of that content. The signature and the chain to a trusted certificate are
//! checked by the `openssl` program (`openssl ts -verify`), as the gate reads history with the
//! `git` program: in `verify`, and when a token arrives.
//!
//! The queue of entries waiting for a token is not a file: it is every sealed entry without
//! one, in a logbook that names an authority.

use crate::gate::TIMESTAMPS;
use crate::hash::hex;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::path::Path;
use std::process::{Command, Stdio};

/// Where an entry's token is kept, from the logbook's root.
pub fn token_path(id: &str) -> String {
    format!("{TIMESTAMPS}/{id}.tsr")
}

/// The entry a token's path (from the logbook's root) names.
pub fn token_id(path: &str) -> Option<&str> {
    let name = path.strip_prefix(TIMESTAMPS)?.strip_prefix('/')?;
    let id = name.strip_suffix(".tsr")?;
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

/// Whether a path (from the logbook's root) is a CA certificate the logbook trusts for its
/// tokens.
pub fn is_certificate(path: &str) -> bool {
    path.strip_prefix(TIMESTAMPS)
        .and_then(|p| p.strip_prefix('/'))
        .is_some_and(|n| n.ends_with(".pem") && !n.contains('/') && n.len() > 4)
}

// ---------------------------------------------------------------------------------------------
// DER, as much as RFC 3161 needs

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const INTEGER: u8 = 0x02;
const BOOLEAN: u8 = 0x01;
const OCTETS: u8 = 0x04;
const NULL: u8 = 0x05;
const OID: u8 = 0x06;
const GENERALIZED_TIME: u8 = 0x18;
const CONTEXT_0: u8 = 0xA0;

const OID_SHA256: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
const OID_SHA384: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02];
const OID_SHA512: &[u8] = &[0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x03];
const OID_SIGNED_DATA: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x02];
const OID_TST_INFO: &[u8] = &[
    0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x10, 0x01, 0x04,
];
const OID_MESSAGE_DIGEST: &[u8] = &[0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x04];
const OID_COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];

fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let n = body.len();
    if n < 0x80 {
        out.push(n as u8);
    } else {
        let bytes: Vec<u8> = n
            .to_be_bytes()
            .into_iter()
            .skip_while(|b| *b == 0)
            .collect();
        out.push(0x80 | bytes.len() as u8);
        out.extend(bytes);
    }
    out.extend_from_slice(body);
    out
}

/// An unsigned integer's DER content: no leading zeros, and one zero before a high bit.
fn unsigned(bytes: &[u8]) -> Vec<u8> {
    let trimmed: Vec<u8> = bytes.iter().copied().skip_while(|b| *b == 0).collect();
    match trimmed.first() {
        None => vec![0],
        Some(b) if b & 0x80 != 0 => std::iter::once(0).chain(trimmed).collect(),
        Some(_) => trimmed,
    }
}

/// One DER element: its tag and its content.
#[derive(Clone, Copy)]
struct Tlv<'a> {
    tag: u8,
    body: &'a [u8],
}

/// DER elements one after another.
struct Der<'a>(&'a [u8]);

impl<'a> Der<'a> {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn peek(&self) -> Option<u8> {
        self.0.first().copied()
    }

    fn next(&mut self) -> Result<Tlv<'a>, String> {
        let d = self.0;
        let short = || "the token is cut short".to_string();
        let tag = *d.first().ok_or_else(short)?;
        if tag & 0x1F == 0x1F {
            return Err("the token uses a tag this reader does not know".into());
        }
        let first = *d.get(1).ok_or_else(short)?;
        let (len, head) = if first < 0x80 {
            (first as usize, 2)
        } else {
            let n = (first & 0x7F) as usize;
            if n == 0 || n > 4 {
                return Err("the token is not DER (a length of no fixed size)".into());
            }
            let bytes = d.get(2..2 + n).ok_or_else(short)?;
            (
                bytes.iter().fold(0usize, |a, b| (a << 8) | *b as usize),
                2 + n,
            )
        };
        let end = head.checked_add(len).ok_or_else(short)?;
        let raw = d.get(..end).ok_or_else(short)?;
        self.0 = &d[end..];
        Ok(Tlv {
            tag,
            body: &raw[head..],
        })
    }

    fn expect(&mut self, tag: u8, what: &str) -> Result<Tlv<'a>, String> {
        let t = self.next().map_err(|e| format!("{e} (reading {what})"))?;
        if t.tag != tag {
            return Err(format!("the token's {what} is not where RFC 3161 puts it"));
        }
        Ok(t)
    }
}

fn inside(t: Tlv<'_>) -> Der<'_> {
    Der(t.body)
}

/// A dotted OID.
fn oid_text(body: &[u8]) -> String {
    let mut parts: Vec<u64> = Vec::new();
    let mut acc: u64 = 0;
    for (i, b) in body.iter().enumerate() {
        acc = (acc << 7) | (*b & 0x7F) as u64;
        if b & 0x80 == 0 {
            if parts.is_empty() && i < body.len() {
                let first = (acc / 40).min(2);
                parts.push(first);
                parts.push(acc - first * 40);
            } else {
                parts.push(acc);
            }
            acc = 0;
        }
    }
    parts
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

/// `YYYYMMDDHHMMSS[.f]Z` as RFC 3339, `YYYY-MM-DDTHH:MM:SS[.f]Z`.
fn generalized_time(body: &[u8]) -> Result<String, String> {
    let s = std::str::from_utf8(body).map_err(|_| "the token's time is not text")?;
    let bad = || format!("the token's time `{s}` is not a UTC GeneralizedTime");
    let digits = s.get(..14).ok_or_else(bad)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) || !s.ends_with('Z') {
        return Err(bad());
    }
    let frac = &s[14..s.len() - 1];
    if !(frac.is_empty()
        || frac.starts_with('.') && frac.len() > 1 && frac[1..].bytes().all(|b| b.is_ascii_digit()))
    {
        return Err(bad());
    }
    let t = format!(
        "{}-{}-{}T{}:{}:{}{frac}Z",
        &digits[..4],
        &digits[4..6],
        &digits[6..8],
        &digits[8..10],
        &digits[10..12],
        &digits[12..14]
    );
    crate::date::instant(&t).ok_or_else(bad)?;
    Ok(t)
}

// ---------------------------------------------------------------------------------------------
// Requests and tokens

/// A `TimeStampReq` over a SHA-256 (`sha256:<hex>` or bare hex), with a nonce, asking for the
/// authority's certificate in the token.
pub fn request(hash: &str, nonce: &[u8]) -> Result<Vec<u8>, String> {
    let digest = digest_bytes(hash)?;
    let alg = tlv(SEQUENCE, &[tlv(OID, OID_SHA256), tlv(NULL, &[])].concat());
    let imprint = tlv(SEQUENCE, &[alg, tlv(OCTETS, &digest)].concat());
    Ok(tlv(
        SEQUENCE,
        &[
            tlv(INTEGER, &[1]),
            imprint,
            tlv(INTEGER, &unsigned(nonce)),
            tlv(BOOLEAN, &[0xFF]),
        ]
        .concat(),
    ))
}

/// A fresh nonce: eight random bytes.
pub fn nonce() -> [u8; 8] {
    let mut n = [0u8; 8];
    if getrandom::fill(&mut n).is_err() {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1);
        n = (t as u64).to_be_bytes();
    }
    n
}

fn digest_bytes(hash: &str) -> Result<Vec<u8>, String> {
    let h = hash.strip_prefix("sha256:").unwrap_or(hash);
    if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("`{hash}` is not a SHA-256"));
    }
    Ok((0..32)
        .map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0))
        .collect())
}

/// What a token says.
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Token {
    /// When the authority saw the hash: RFC 3339, in UTC. The entry's audit time.
    pub time: String,
    /// The token's serial number, in hex.
    pub serial: String,
    /// The authority's policy, a dotted OID.
    pub policy: String,
    /// The authority's name in the token (its common name), when it gives one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authority: Option<String>,
    /// The SHA-256 it covers, `sha256:<hex>`.
    pub hash: String,
    #[serde(skip)]
    pub nonce: Option<Vec<u8>>,
}

/// The first common name in a DER Name, anywhere inside `body`.
fn common_name(body: &[u8]) -> Option<String> {
    let mut d = Der(body);
    while !d.is_empty() {
        let t = d.next().ok()?;
        if t.tag == SEQUENCE {
            let mut i = inside(t);
            if let (Ok(o), Ok(v)) = (i.next(), i.next())
                && o.tag == OID
                && o.body == OID_COMMON_NAME
            {
                return Some(String::from_utf8_lossy(v.body).into_owned());
            }
        }
        if t.tag & 0x20 != 0
            && let Some(n) = common_name(t.body)
        {
            return Some(n);
        }
    }
    None
}

fn digest_with(alg: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    match alg {
        a if a == OID_SHA256 => Some(Sha256::digest(bytes).to_vec()),
        a if a == OID_SHA384 => Some(Sha384::digest(bytes).to_vec()),
        a if a == OID_SHA512 => Some(Sha512::digest(bytes).to_vec()),
        _ => None,
    }
}

/// The token in a `TimeStampResp` (as the logbook keeps it) or a bare token: its content's
/// fields, after checking that the response grants it, that it holds a `TSTInfo` over a
/// SHA-256, and that its signer's `messageDigest` is that content's digest.
pub fn read(der: &[u8]) -> Result<Token, String> {
    let mut top = Der(der);
    let first = top.expect(SEQUENCE, "response")?;
    if !top.is_empty() {
        return Err("the token has bytes after its end".into());
    }
    let mut d = inside(first);
    // A response starts with its status; a bare token with its content type.
    let content_info = if d.peek() == Some(SEQUENCE) {
        let status = d.expect(SEQUENCE, "status")?;
        let mut s = inside(status);
        let code = s.expect(INTEGER, "status")?;
        let code = code.body.iter().fold(0u64, |a, b| (a << 8) | *b as u64);
        if code > 1 {
            let text = (!s.is_empty())
                .then(|| s.next().ok())
                .flatten()
                .filter(|t| t.tag == SEQUENCE)
                .map(|t| {
                    let mut texts = Vec::new();
                    let mut i = inside(t);
                    while let Ok(x) = i.next() {
                        texts.push(String::from_utf8_lossy(x.body).into_owned());
                    }
                    texts.join("; ")
                })
                .filter(|t| !t.is_empty());
            return Err(match text {
                Some(t) => format!("the authority refused the request (status {code}: {t})"),
                None => format!("the authority refused the request (status {code})"),
            });
        }
        d.expect(SEQUENCE, "token")?
    } else {
        first
    };
    let mut ci = inside(content_info);
    let ty = ci.expect(OID, "content type")?;
    if ty.body != OID_SIGNED_DATA {
        return Err("the token is not CMS signed data".into());
    }
    let explicit = ci.expect(CONTEXT_0, "signed data")?;
    let mut sd = inside(inside(explicit).expect(SEQUENCE, "signed data")?);
    sd.expect(INTEGER, "signed data's version")?;
    sd.expect(SET, "digest algorithms")?;
    let mut encap = inside(sd.expect(SEQUENCE, "content")?);
    let ety = encap.expect(OID, "content type")?;
    if ety.body != OID_TST_INFO {
        return Err("the token's content is not a TSTInfo".into());
    }
    let econtent = inside(encap.expect(CONTEXT_0, "content")?).expect(OCTETS, "content")?;
    let tst_der = econtent.body;
    // Certificates [0] and CRLs [1] may come before the signers.
    let mut signers = None;
    while !sd.is_empty() {
        let t = sd.next()?;
        if t.tag == SET {
            signers = Some(t);
        }
    }
    let signers = signers.ok_or("the token has no signer")?;
    let mut si = inside(inside(signers).expect(SEQUENCE, "signer")?);
    si.expect(INTEGER, "signer's version")?;
    si.next()?; // who signed: issuer and serial, or a key identifier
    let mut dalg = inside(si.expect(SEQUENCE, "signer's digest algorithm")?);
    let dalg = dalg.expect(OID, "signer's digest algorithm")?;
    let attrs = si.expect(CONTEXT_0, "signed attributes")?;
    let mut message_digest = None;
    let mut a = inside(attrs);
    while !a.is_empty() {
        let mut attr = inside(a.expect(SEQUENCE, "attribute")?);
        let o = attr.expect(OID, "attribute's type")?;
        if o.body == OID_MESSAGE_DIGEST {
            let mut vals = inside(attr.expect(SET, "attribute's values")?);
            message_digest = Some(vals.expect(OCTETS, "message digest")?.body);
        }
    }
    let message_digest = message_digest.ok_or("the token's signer gives no message digest")?;
    if let Some(dg) = digest_with(dalg.body, tst_der)
        && dg != message_digest
    {
        return Err("the token's signed digest is not its content's: it was altered".into());
    }
    // The TSTInfo.
    let mut tst = inside(Der(tst_der).expect(SEQUENCE, "TSTInfo")?);
    tst.expect(INTEGER, "TSTInfo's version")?;
    let policy = oid_text(tst.expect(OID, "policy")?.body);
    let mut imprint = inside(tst.expect(SEQUENCE, "message imprint")?);
    let mut alg = inside(imprint.expect(SEQUENCE, "imprint's algorithm")?);
    let alg = alg.expect(OID, "imprint's algorithm")?;
    if alg.body != OID_SHA256 {
        return Err(format!(
            "the token covers a hash other than SHA-256 ({})",
            oid_text(alg.body)
        ));
    }
    let hashed = imprint.expect(OCTETS, "imprint")?.body;
    let serial = hex(tst.expect(INTEGER, "serial number")?.body);
    let time = generalized_time(tst.expect(GENERALIZED_TIME, "time")?.body)?;
    let mut nonce = None;
    let mut authority = None;
    while !tst.is_empty() {
        let t = tst.next()?;
        match t.tag {
            INTEGER => nonce = Some(t.body.to_vec()),
            CONTEXT_0 => authority = common_name(t.body),
            _ => {}
        }
    }
    Ok(Token {
        time,
        serial,
        policy,
        authority,
        hash: format!("sha256:{}", hex(hashed)),
        nonce,
    })
}

/// [`read`], and that the token covers `hash` (the entry's bytes' SHA-256, `sha256:<hex>`).
pub fn check(der: &[u8], hash: &str) -> Result<Token, String> {
    let t = read(der)?;
    let want = format!("sha256:{}", hex(&digest_bytes(hash)?));
    if t.hash != want {
        return Err("the token covers other bytes than the entry's".into());
    }
    Ok(t)
}

/// [`check`] of an authority's answer to a request with `nonce`.
pub fn check_answer(der: &[u8], hash: &str, nonce: &[u8]) -> Result<Token, String> {
    let t = check(der, hash)?;
    if t.nonce.as_deref().map(unsigned) != Some(unsigned(nonce)) {
        return Err("the authority's answer is not to this request (its nonce differs)".into());
    }
    Ok(t)
}

/// Whether the `openssl` program is here, to check tokens' signatures.
pub fn openssl_available() -> bool {
    Command::new("openssl")
        .arg("version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// A token's signature and its chain to one of `ca_file`'s certificates, as at the token's
/// own time, through `openssl ts -verify`. `token_file` holds the token as the logbook keeps
/// it.
pub fn verify_signature(token_file: &Path, token: &Token, ca_file: &Path) -> Result<(), String> {
    let at = crate::date::instant(&token.time)
        .map(|(s, _)| s)
        .ok_or("the token's time cannot be read")?;
    let digest = token.hash.strip_prefix("sha256:").unwrap_or(&token.hash);
    let out = Command::new("openssl")
        .args(["ts", "-verify", "-digest", digest, "-in"])
        .arg(token_file)
        .arg("-CAfile")
        .arg(ca_file)
        .args(["-attime", &at.to_string()])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("the `openssl` program, which checks tokens, could not run: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if out.status.success() && stdout.contains("Verification: OK") {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&out.stderr);
    let why = stderr
        .lines()
        .filter(|l| !l.starts_with("Using configuration"))
        .filter_map(|l| l.rsplit(':').next())
        .map(str::trim)
        .rfind(|l| !l.is_empty())
        .unwrap_or("its signature does not verify");
    Err(format!(
        "the token's signature does not verify against the logbook's authority certificates: {why}"
    ))
}

/// A file of this process's own in the system's temporary folder, removed when dropped: for
/// `openssl` and `git`, which read files.
pub struct Scratch(std::path::PathBuf);

impl Scratch {
    pub fn new(bytes: &[u8], ext: &str) -> std::io::Result<Scratch> {
        use std::io::Write;
        use std::sync::atomic::{AtomicU64, Ordering};
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "ox-logbook-{}-{n}-{}.{ext}",
            std::process::id(),
            hex(&nonce())
        ));
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let s = Scratch(path);
        f.write_all(bytes)?;
        Ok(s)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests;
