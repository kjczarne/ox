//! Tokens asked of an invented authority, served on this machine (OX-164).

use super::super::tests::vault;
use crate::rpc::dispatch;
use ox_logbook::testing::{BLI, EXPR, Tsa, unreachable_url};
use serde_json::{Value, json};
use std::path::Path;

/// `Lab/`'s config naming `url`, noticed by the vault.
fn name_authority(v: &crate::vault::Vault, root: &Path, url: &str) {
    let f = root.join("Lab/.logbook/config.toml");
    let c = std::fs::read_to_string(&f).unwrap();
    let c = match c.find("authorities = [") {
        Some(i) => {
            let end = i + c[i..].find(']').unwrap() + 1;
            format!("{}authorities = [\"{url}\"]{}", &c[..i], &c[end..])
        }
        None => panic!("no authorities in {c}"),
    };
    std::fs::write(&f, c).unwrap();
    v.handle_fs_events([f]);
}

fn bar(v: &crate::vault::Vault, path: &str) -> Value {
    dispatch(v, "logbook.bar", json!({ "path": path })).unwrap()
}

#[test]
fn ox_164_sealing_asks_for_a_token_and_offline_the_entry_waits() {
    let (d, v, _) = vault();
    let root = d.path();
    let tsa_dir = tempfile::tempdir().unwrap();
    let t = Tsa::new(tsa_dir.path(), "Invented Timestamps");
    // No authority named: nothing is asked, nothing waits.
    assert_eq!(bar(&v, "Lab/entries/expression.md")["stamp"], Value::Null);
    // Offline: sealing works, and the entry waits, as does the one sealed before.
    name_authority(&v, root, &unreachable_url());
    assert_eq!(
        bar(&v, "Lab/entries/expression.md")["stamp"],
        json!({ "waiting": true })
    );
    let w = dispatch(&v, "logbook.seal", json!({ "id": BLI })).unwrap();
    assert_eq!(w["stamp"]["waiting"], true, "{w}");
    assert!(
        w["stamp"]["error"]
            .as_str()
            .unwrap()
            .contains("cannot be reached"),
        "{w}"
    );
    assert!(!root.join("Lab/.logbook/timestamps").exists());
    let s = dispatch(&v, "logbook.timestamp", json!({})).unwrap();
    assert_eq!(s["stamped"], json!([]));
    let mut waiting: Vec<String> = serde_json::from_value(s["waiting"].clone()).unwrap();
    waiting.sort();
    assert_eq!(waiting, [EXPR, BLI]);
    // Online, with the authority's certificate kept: both get their tokens, checked and
    // written once, and the bars say when.
    std::fs::create_dir_all(root.join("Lab/.logbook/timestamps")).unwrap();
    std::fs::write(
        root.join("Lab/.logbook/timestamps/invented.pem"),
        t.ca_pem(),
    )
    .unwrap();
    name_authority(&v, root, &t.serve());
    let s = dispatch(&v, "logbook.timestamp", json!({})).unwrap();
    assert_eq!(s["waiting"], json!([]), "{s}");
    let stamped: Vec<&str> = s["stamped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["path"].as_str().unwrap())
        .collect();
    assert_eq!(stamped.len(), 2, "{s}");
    for p in &stamped {
        assert!(root.join(p).is_file(), "{p}");
    }
    let b = bar(&v, "Lab/entries/bli.md");
    assert_eq!(b["stamp"]["waiting"], false, "{b}");
    assert_eq!(b["stamp"]["authority"], "Invented Timestamps");
    assert!(ox_logbook::date::is_date(
        b["stamp"]["time"].as_str().unwrap()
    ));
    // The gate and verify agree with them.
    let verified = dispatch(&v, "logbook.verify", json!({ "at": "Lab" })).unwrap();
    assert_eq!(verified["errors"], 0, "{verified}");
    assert!(!verified.to_string().contains("LB70"), "{verified}");
    // Asked again, nothing is waiting, and a token is never written over.
    let before = std::fs::read(root.join(stamped[0])).unwrap();
    let s = dispatch(&v, "logbook.timestamp", json!({})).unwrap();
    assert_eq!(
        (s["stamped"].clone(), s["waiting"].clone()),
        (json!([]), json!([]))
    );
    assert_eq!(std::fs::read(root.join(stamped[0])).unwrap(), before);
}

#[test]
fn ox_164_a_token_from_an_authority_the_logbook_does_not_trust_is_not_kept() {
    let (d, v, _) = vault();
    let root = d.path();
    let tsa_dir = tempfile::tempdir().unwrap();
    let t = Tsa::new(&tsa_dir.path().join("a"), "Invented Timestamps");
    let other = Tsa::new(&tsa_dir.path().join("b"), "Another Authority");
    std::fs::create_dir_all(root.join("Lab/.logbook/timestamps")).unwrap();
    std::fs::write(
        root.join("Lab/.logbook/timestamps/other.pem"),
        other.ca_pem(),
    )
    .unwrap();
    name_authority(&v, root, &t.serve());
    let w = dispatch(&v, "logbook.seal", json!({ "id": BLI })).unwrap();
    assert_eq!(w["stamp"]["waiting"], true, "{w}");
    assert!(
        w["stamp"]["error"]
            .as_str()
            .unwrap()
            .contains("does not verify"),
        "{w}"
    );
    assert!(
        !root
            .join("Lab/.logbook/timestamps")
            .join(format!("{BLI}.tsr"))
            .exists()
    );
}
