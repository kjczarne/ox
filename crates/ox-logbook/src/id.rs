//! Record IDs (Hydrox's FR-4, OX-149): `<PREFIX>-<ULID>`, such as
//! `VHH-01JDAX3K9Q7M2V8T4N6R0P5W1C`. A ULID is 48 bits of milliseconds and 80 random bits in
//! Crockford's base 32, so IDs minted offline on different clones never collide, and sort by
//! when they were made.

use regex::Regex;
use std::sync::LazyLock;
use std::time::{SystemTime, UNIX_EPOCH};

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// An ID, as a regular expression (also used in schemas): a prefix, `-`, and a ULID.
pub const PATTERN: &str = r"^([A-Z][A-Z0-9]{0,15})-([0-9A-HJKMNP-TV-Z]{26})$";

static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(PATTERN).unwrap());
static PREFIX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9]{0,15}$").unwrap());

/// A ULID from a time in milliseconds and 80 random bits.
pub fn ulid_from(ms: u64, random: [u8; 10]) -> String {
    let mut v: u128 = (ms as u128 & ((1 << 48) - 1)) << 80;
    for (i, b) in random.iter().enumerate() {
        v |= (*b as u128) << (8 * (9 - i));
    }
    (0..26)
        .map(|i| ALPHABET[((v >> (125 - 5 * i)) & 31) as usize] as char)
        .collect()
}

/// A new ULID.
pub fn ulid() -> String {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let mut random = [0u8; 10];
    getrandom::fill(&mut random).expect("the system's random numbers");
    ulid_from(ms, random)
}

/// A new ID with `prefix`.
pub fn mint(prefix: &str) -> String {
    format!("{prefix}-{}", ulid())
}

/// Whether `s` is a well-formed ID.
pub fn is_id(s: &str) -> bool {
    ID.is_match(s)
}

/// An ID's prefix, if it is one.
pub fn prefix_of(s: &str) -> Option<&str> {
    ID.captures(s).map(|c| c.get(1).unwrap().as_str())
}

/// Whether `p` can prefix IDs: a capital letter, then up to 15 capitals or digits.
pub fn is_prefix(p: &str) -> bool {
    PREFIX.is_match(p)
}

/// An ID's ULID, which sorts by when it was minted whatever the prefix (or the whole string,
/// when it is not an ID).
pub fn ulid_of(s: &str) -> &str {
    s.split_once('-').map_or(s, |(_, u)| u)
}

/// Whether `a` was minted before `b`.
pub fn minted_before(a: &str, b: &str) -> bool {
    (ulid_of(a), a) < (ulid_of(b), b)
}

/// The time an ID was minted, in milliseconds since 1970.
pub fn minted_ms(id: &str) -> Option<u64> {
    let c = ID.captures(id)?;
    let ulid = c.get(2)?.as_str();
    let mut v: u128 = 0;
    for ch in ulid.bytes() {
        let d = ALPHABET.iter().position(|a| *a == ch)? as u128;
        v = (v << 5) | d;
    }
    Some((v >> 80) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ox_149_ulids_encode_time_then_randomness() {
        assert_eq!(ulid_from(0, [0; 10]), "00000000000000000000000000");
        assert_eq!(
            ulid_from(u64::MAX, [0xff; 10]),
            "7ZZZZZZZZZZZZZZZZZZZZZZZZZ"
        );
        // The ULID spec's two examples.
        assert!(ulid_from(1_469_918_176_385, [0; 10]).starts_with("01ARYZ6S41"));
        let u = ulid_from(1_469_922_850_259, [0; 10]);
        assert!(u.starts_with("01ARZ3NDEK"), "{u}");
        let id = format!("VHH-{u}");
        assert_eq!(minted_ms(&id), Some(1_469_922_850_259));
    }

    #[test]
    fn ox_149_mints_well_formed_ids_that_sort_by_time() {
        let a = mint("SMP");
        assert!(is_id(&a), "{a}");
        assert_eq!(prefix_of(&a), Some("SMP"));
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = mint("SMP");
        assert!(a < b && a != b);
        assert!(!is_id("SMP-01JDAX3K9Q7M2V8T4N6R0P5W1"), "too short");
        assert!(!is_id("smp-01JDAX3K9Q7M2V8T4N6R0P5W1C"), "lower case");
        assert!(
            !is_id("SMP-01JDAX3K9Q7M2V8T4N6R0P5WIL"),
            "I and L are not Crockford"
        );
        assert!(is_prefix("EXP") && is_prefix("ML2") && !is_prefix("2X") && !is_prefix("A-B"));
    }
}
