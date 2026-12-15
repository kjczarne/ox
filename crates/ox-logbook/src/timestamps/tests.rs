use super::*;
use crate::hash::sha256;
use crate::testing::Tsa;

fn tsa(name: &str) -> (tempfile::TempDir, Tsa) {
    let d = tempfile::tempdir().unwrap();
    let t = Tsa::new(&d.path().join("tsa"), name);
    (d, t)
}

#[test]
fn ox_164_tokens_and_certificates_have_their_places() {
    assert_eq!(token_path("EXP-01J"), ".logbook/timestamps/EXP-01J.tsr");
    assert_eq!(token_id(".logbook/timestamps/EXP-01J.tsr"), Some("EXP-01J"));
    assert_eq!(token_id(".logbook/timestamps/a/EXP-01J.tsr"), None);
    assert_eq!(token_id(".logbook/timestamps/EXP-01J.pem"), None);
    assert_eq!(token_id("entries/EXP-01J.tsr"), None);
    assert!(is_certificate(".logbook/timestamps/invented-tsa.pem"));
    assert!(!is_certificate(".logbook/timestamps/.pem"));
    assert!(!is_certificate(".logbook/tsa.pem"));
}

#[test]
fn ox_164_a_request_is_der_an_authority_reads() {
    let hash = sha256(b"an entry\n");
    let q = request(&hash, &[0x80, 1, 2, 3, 4, 5, 6, 7]).unwrap();
    // A SEQUENCE: version 1, SHA-256 imprint, a positive nonce, and the certificate asked for.
    assert_eq!(q[0], SEQUENCE);
    assert!(q.windows(OID_SHA256.len()).any(|w| w == OID_SHA256));
    assert!(
        q.windows(9)
            .any(|w| w == [INTEGER, 9, 0, 0x80, 1, 2, 3, 4, 5])
    );
    assert!(q.ends_with(&[BOOLEAN, 1, 0xFF]));
    assert!(request("sha256:abc", &[1]).is_err());
}

#[test]
fn ox_164_a_token_is_read_and_checked_against_the_entry() {
    let (_d, t) = tsa("Invented Timestamps");
    let hash = sha256(b"---\nid: EXP-1\n---\n");
    let n = nonce();
    let der = t.reply(&request(&hash, &n).unwrap());
    let tok = check_answer(&der, &hash, &n).unwrap();
    assert_eq!(tok.hash, hash);
    assert_eq!(tok.policy, "1.2.3.4.1");
    assert_eq!(tok.authority.as_deref(), Some("Invented Timestamps"));
    assert!(crate::date::is_date(&tok.time), "{}", tok.time);
    let (secs, _) = crate::date::instant(&tok.time).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    assert!((now - secs).abs() < 120, "{} is now", tok.time);
    // Other bytes, another request.
    let other = sha256(b"another entry\n");
    assert!(check(&der, &other).unwrap_err().contains("other bytes"));
    assert!(
        check_answer(&der, &hash, &[9, 9])
            .unwrap_err()
            .contains("nonce")
    );
}

#[test]
fn ox_164_an_altered_or_broken_token_is_refused() {
    let (_d, t) = tsa("Invented Timestamps");
    let hash = sha256(b"entry");
    let der = t.token(&hash);
    // The time, inside the signed content: the signer's digest no longer matches.
    let i = der
        .windows(2)
        .position(|w| w[0] == GENERALIZED_TIME && w[1] == 15)
        .expect("a GeneralizedTime");
    let mut altered = der.clone();
    altered[i + 2 + 3] = if altered[i + 5] == b'0' { b'1' } else { b'0' };
    assert!(read(&altered).unwrap_err().contains("altered"));
    assert!(read(&der[..der.len() / 2]).is_err());
    assert!(read(b"not a token").is_err());
    let mut longer = der.clone();
    longer.push(0);
    assert!(read(&longer).is_err());
}

#[test]
fn ox_164_a_refusal_from_the_authority_says_why() {
    let text = tlv(0x0C, b"unsupported algorithm");
    let status = tlv(
        SEQUENCE,
        &[tlv(INTEGER, &[2]), tlv(SEQUENCE, &text)].concat(),
    );
    let resp = tlv(SEQUENCE, &status);
    let e = read(&resp).unwrap_err();
    assert!(
        e.contains("refused") && e.contains("unsupported algorithm"),
        "{e}"
    );
}

#[test]
fn ox_164_a_signature_is_checked_against_the_logbooks_certificates() {
    let (d, t) = tsa("Invented Timestamps");
    let (_d2, other) = tsa("Another Authority");
    let hash = sha256(b"entry");
    let der = t.token(&hash);
    let tok = check(&der, &hash).unwrap();
    let file = d.path().join("EXP.tsr");
    std::fs::write(&file, &der).unwrap();
    let ca = d.path().join("trusted.pem");
    std::fs::write(&ca, t.ca_pem()).unwrap();
    verify_signature(&file, &tok, &ca).unwrap();
    // Trusting only another authority.
    std::fs::write(&ca, other.ca_pem()).unwrap();
    let e = verify_signature(&file, &tok, &ca).unwrap_err();
    assert!(e.contains("does not verify"), "{e}");
    // Both: the right one is found.
    std::fs::write(&ca, format!("{}{}", other.ca_pem(), t.ca_pem())).unwrap();
    verify_signature(&file, &tok, &ca).unwrap();
}
