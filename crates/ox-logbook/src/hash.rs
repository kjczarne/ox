//! SHA-256 addresses (`sha256:<hex>`) for files, blobs and identities.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// `sha256:` and the lowercase hex digest of `bytes`.
pub fn sha256(bytes: &[u8]) -> String {
    format!("sha256:{}", hex(&Sha256::digest(bytes)))
}

/// Lowercase hex.
pub fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Whether `s` is a `sha256:` address.
pub fn is_sha256(s: &str) -> bool {
    s.strip_prefix("sha256:").is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

/// JSON with sorted keys and no spaces: one text for one value, whatever order it was read in.
pub fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_json(&mut out, v);
    out
}

fn write_json(out: &mut String, v: &Value) {
    match v {
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(k).unwrap());
                out.push(':');
                write_json(out, &m[k.as_str()]);
            }
            out.push('}');
        }
        Value::Array(a) => {
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json(out, x);
            }
            out.push(']');
        }
        _ => out.push_str(&v.to_string()),
    }
}

/// An entity's identity hash (Hydrox's FR-4): the SHA-256 of its `identity` block as canonical
/// JSON, leaving out `identity_hash` itself.
pub fn identity_hash(identity: &Value) -> String {
    let mut v = identity.clone();
    if let Value::Object(m) = &mut v {
        m.remove("identity_hash");
    }
    sha256(canonical_json(&v).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ox_149_hashes_are_sha256_addresses() {
        assert_eq!(
            sha256(b"abc"),
            "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(is_sha256(&sha256(b"")));
        assert!(!is_sha256("sha256:ABC") && !is_sha256("md5:00"));
    }

    #[test]
    fn ox_149_identity_hashes_ignore_key_order_and_the_hash_itself() {
        let a = json!({"chains": [{"role": "VHH", "aa": "ACDE"}], "note": 1});
        let b = json!({"note": 1, "chains": [{"aa": "ACDE", "role": "VHH"}], "identity_hash": "sha256:00"});
        assert_eq!(identity_hash(&a), identity_hash(&b));
        assert_ne!(
            identity_hash(&a),
            identity_hash(&json!({"chains": [{"role": "VHH", "aa": "ACDF"}], "note": 1}))
        );
        assert_eq!(
            canonical_json(&json!({"b": [1, {"d": null, "c": "x"}], "a": true})),
            r#"{"a":true,"b":[1,{"c":"x","d":null}]}"#
        );
    }
}
