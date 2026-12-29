//! Which calendars this device shows, fetching them, and the copies it keeps so that they are
//! there offline. The copies are in the device's own folder beside its settings, never in the
//! vault. What an address is does not appear in any message: whoever has it can read the
//! calendar.

use super::PREFIX;
use super::ics::{Feed, Here, Occurrence};
use crate::events::{self, FromCalendar, Item, Kind};
use crate::vault::{Error, Result, Vault};
use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const LARGEST: u64 = 32 * 1024 * 1024;
/// Fetched by one window, another need not a moment later.
const LATELY: i64 = 60;

/// `[plugins.timeline.calendars.<id>]`, in this device's settings.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub name: String,
    pub address: String,
    pub color: String,
    /// Its meetings count for `{{meetings}}` and the headings for a day's meetings.
    pub meetings: bool,
    pub on: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            name: String::new(),
            address: String::new(),
            color: String::new(),
            meetings: false,
            on: true,
        }
    }
}

/// The calendars in the settings; an error when they do not read.
pub fn configured(
    cfg: &crate::config::Config,
) -> std::result::Result<BTreeMap<String, Config>, String> {
    match cfg.plugins.get("timeline").and_then(|t| t.get("calendars")) {
        None => Ok(BTreeMap::new()),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("[plugins.timeline.calendars] in this device's settings: {e}")),
    }
}

/// A calendar shown: what the settings say of it, and its events.
pub struct Calendar {
    pub id: String,
    config: Config,
    feed: Arc<Feed>,
}

impl Calendar {
    pub fn new(id: &str, config: Config, feed: Arc<Feed>) -> Calendar {
        Calendar {
            id: id.to_string(),
            config,
            feed,
        }
    }

    pub fn name(&self) -> &str {
        &self.config.name
    }

    pub fn color(&self) -> &str {
        &self.config.color
    }

    /// Its events on some days, as the vault's own are listed.
    pub fn items(&self, from: NaiveDate, to: NaiveDate) -> Vec<Item> {
        self.feed
            .on(from, to)
            .into_iter()
            .map(|o| self.item(&o))
            .collect()
    }

    fn item(&self, o: &Occurrence) -> Item {
        let e = &self.feed.events[o.event];
        let day = o.start.date();
        let start = events::hhmm(Occurrence::minutes(o.start));
        let path = format!("{PREFIX}{}", self.id);
        Item {
            key: format!("{path}:{}@{day}T{start}", e.uid),
            path,
            line: 0,
            raw: e.uid.clone(),
            kind: Kind::Calendar,
            title: e.title.clone(),
            day,
            date: day,
            end_date: o.last_day(),
            start: (!o.all_day).then_some(start),
            end: (!o.all_day && o.end > o.start).then(|| events::hhmm(Occurrence::minutes(o.end))),
            all_day: o.all_day,
            repeat: e.repeat.clone(),
            first: day,
            until: None,
            remind: None,
            color: Some(self.config.color.clone()).filter(|c| !c.trim().is_empty()),
            location: e.location.clone(),
            wants_notes: self.config.meetings,
            tags: vec![],
            notes: None,
            task: None,
            warning: None,
            calendar: Some(FromCalendar {
                id: self.id.clone(),
                name: self.config.name.clone(),
                uid: e.uid.clone(),
                of_day: o.of_day,
                url: e.url.clone(),
                description: e.description.clone(),
            }),
        }
    }

    /// Whether an event is still in it, on that day of its rule if it repeats.
    pub fn holds(&self, uid: &str, day: Option<NaiveDate>) -> bool {
        self.feed.holds(uid, day)
    }
}

/// A copy on this device, and the file it is kept in.
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Copy {
    /// Of the address: with another one, the copy is another calendar's.
    of: String,
    fetched: Option<DateTime<Utc>>,
    etag: Option<String>,
    modified: Option<String>,
    text: String,
}

struct Kept {
    copy: Copy,
    feed: Arc<Feed>,
}

type Tried = (DateTime<Utc>, Option<String>);

#[derive(Default)]
pub struct State {
    kept: Mutex<HashMap<String, Kept>>,
    /// The last try to fetch each, and what went wrong.
    tried: Mutex<HashMap<String, Tried>>,
    /// One fetch at a time.
    fetching: Mutex<()>,
    /// Another zone than this device's (tests).
    pub(super) here: Mutex<Here>,
}

fn sign(address: &str) -> String {
    format!(
        "{:016x}",
        xxhash_rust::xxh3::xxh3_64(address.trim().as_bytes())
    )
}

fn folder(v: &Vault) -> Option<PathBuf> {
    let l = v.local();
    Some(l.device_dir.or(l.computer_dir)?.join("calendars"))
}

/// An ID the settings can hold: letters, digits, `-` and `_`.
fn valid(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn read_copy(dir: &Path, id: &str) -> Option<Copy> {
    serde_json::from_str(&std::fs::read_to_string(dir.join(format!("{id}.json"))).ok()?).ok()
}

/// Write a copy, for this user's eyes alone.
fn write_copy(dir: &Path, id: &str, c: &Copy) -> std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!("{id}.json.{}.tmp", std::process::id()));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o.open(&tmp)?
        .write_all(serde_json::to_string(c)?.as_bytes())?;
    std::fs::rename(&tmp, dir.join(format!("{id}.json")))
}

/// The timeline plugin, which is what shows them.
fn enabled(cfg: &crate::config::Config) -> bool {
    cfg.plugins
        .get("timeline")
        .and_then(|p| p.get("enabled"))
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Put the calendars the settings name into the index, from this device's copies.
pub fn on_config(v: &Vault) {
    let cfg = v.config();
    let all = if enabled(&cfg) {
        configured(&cfg).unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    let dir = folder(v);
    let here = *v.calendars.here.lock();
    let mut list = vec![];
    {
        let mut kept = v.calendars.kept.lock();
        kept.retain(|id, _| all.contains_key(id));
        for (id, c) in all.into_iter().filter(|(id, c)| valid(id) && c.on) {
            let of = sign(&c.address);
            if kept.get(&id).is_none_or(|k| k.copy.of != of) {
                kept.remove(&id);
                let copy = dir.as_deref().and_then(|d| read_copy(d, &id));
                if let Some(copy) = copy.filter(|k| k.of == of)
                    && let Ok(feed) = Feed::parse(&copy.text, here)
                {
                    let copy = Copy {
                        text: String::new(),
                        ..copy
                    };
                    let feed = Arc::new(feed);
                    kept.insert(id.clone(), Kept { copy, feed });
                }
            }
            if let Some(k) = kept.get(&id) {
                list.push(Arc::new(Calendar::new(&id, c, k.feed.clone())));
            }
        }
    }
    let same =
        {
            let idx = v.index();
            idx.calendars.len() == list.len()
                && idx.calendars.iter().zip(&list).all(|(a, b)| {
                    a.id == b.id && a.config == b.config && Arc::ptr_eq(&a.feed, &b.feed)
                })
        };
    if !same {
        v.set_calendars(list);
    }
}

// ---------------------------------------------------------------------------------------------
// Fetching

/// `webcal://` is `https://` by another name.
fn web_address(a: &str) -> std::result::Result<String, String> {
    let a = a.trim();
    let low = a.to_ascii_lowercase();
    for p in ["webcal://", "webcals://"] {
        if low.starts_with(p) {
            return Ok(format!("https://{}", &a[p.len()..]));
        }
    }
    if low.starts_with("https://") || low.starts_with("http://") {
        return Ok(a.to_string());
    }
    Err("the address begins with https:// or webcal://".into())
}

enum Fetched {
    Same,
    New(Copy),
}

fn fetch(address: &str, old: Option<&Copy>) -> std::result::Result<Fetched, String> {
    let url = web_address(address)?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        // A secure address is not followed to one that is not.
        .https_only(url.to_ascii_lowercase().starts_with("https://"))
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(90)))
        .build()
        .into();
    let mut req = agent
        .get(&url)
        .header("User-Agent", "Ox")
        .header("Accept", "text/calendar, */*;q=0.5");
    if let Some(c) = old {
        if let Some(e) = &c.etag {
            req = req.header("If-None-Match", e);
        }
        if let Some(m) = &c.modified {
            req = req.header("If-Modified-Since", m);
        }
    }
    // The library's own message can have the address in it.
    let mut res = req.call().map_err(|e| match e {
        ureq::Error::HostNotFound => "its server was not found: offline, or a wrong address".into(),
        ureq::Error::Timeout(_) => "its server did not answer in time".into(),
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => "that is not a web address".into(),
        ureq::Error::Tls(_) | ureq::Error::Rustls(_) => "the connection is not secure".into(),
        _ => String::from("its server could not be reached"),
    })?;
    match res.status().as_u16() {
        304 if old.is_some() => return Ok(Fetched::Same),
        200..=299 => {}
        401 | 403 => {
            return Err("its server refuses it: the calendar may not be shared any more".into());
        }
        404 | 410 => return Err("there is no calendar at its address any more".into()),
        n => return Err(format!("its server answered {n}")),
    }
    let head = |k: &str| {
        let h = res.headers().get(k)?.to_str().ok()?;
        Some(h.to_string())
    };
    let (etag, modified) = (head("etag"), head("last-modified"));
    let bytes = res
        .body_mut()
        .with_config()
        .limit(LARGEST)
        .read_to_vec()
        .map_err(|_| "it could not be read to its end".to_string())?;
    Ok(Fetched::New(Copy {
        of: sign(address),
        fetched: Some(Utc::now()),
        etag,
        modified,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    }))
}

/// Take a calendar just fetched, and keep a copy; what went wrong with that.
fn keep(v: &Vault, id: &str, copy: Copy, feed: Feed) -> Option<String> {
    let saved = folder(v).and_then(|d| write_copy(&d, id, &copy).err());
    let copy = Copy {
        text: String::new(),
        ..copy
    };
    let feed = Arc::new(feed);
    let kept = Kept { copy, feed };
    v.calendars.kept.lock().insert(id.to_string(), kept);
    saved.map(|e| format!("its copy could not be kept on this device ({e})"))
}

/// Fetch the calendars shown. What cannot be fetched keeps the copy it has.
fn sync(v: &Vault, force: bool) -> Result<()> {
    let _one = v.calendars.fetching.lock();
    let all = configured(&v.config()).map_err(Error::Invalid)?;
    if !enabled(&v.config()) {
        return Ok(());
    }
    let here = *v.calendars.here.lock();
    for (id, c) in all {
        if !valid(&id) || !c.on {
            continue;
        }
        let now = Utc::now();
        if !force
            && let Some((at, _)) = v.calendars.tried.lock().get(&id)
            && (now - *at).num_seconds() < LATELY
        {
            continue;
        }
        let of = sign(&c.address);
        let old = {
            let kept = v.calendars.kept.lock();
            kept.get(&id).map(|k| k.copy.clone()).filter(|k| k.of == of)
        };
        let got = fetch(&c.address, old.as_ref()).and_then(|f| match f {
            Fetched::Same => Ok(None),
            Fetched::New(copy) => Feed::parse(&copy.text, here).map(|f| Some((copy, f))),
        });
        let error = match got {
            Ok(None) => {
                // The same as before, but looked at now.
                if let Some(k) = v.calendars.kept.lock().get_mut(&id) {
                    k.copy.fetched = Some(now);
                }
                None
            }
            Ok(Some((copy, feed))) => keep(v, &id, copy, feed),
            Err(e) => Some(e),
        };
        v.calendars.tried.lock().insert(id, (now, error));
    }
    on_config(v);
    Ok(())
}

/// The calendars as the UI lists them: all but their addresses.
fn list(v: &Vault) -> Result<Value> {
    let all = configured(&v.config()).map_err(Error::Invalid)?;
    let kept = v.calendars.kept.lock();
    let tried = v.calendars.tried.lock();
    let stamp = |d: DateTime<Utc>| d.to_rfc3339_opts(SecondsFormat::Secs, true);
    let out: Vec<Value> = all
        .iter()
        .map(|(id, c)| {
            let k = kept.get(id);
            json!({
                "id": id,
                "name": c.name,
                "color": c.color,
                "meetings": c.meetings,
                "on": c.on,
                "events": k.map(|k| k.feed.events.len()),
                "fetched": k.and_then(|k| k.copy.fetched).map(stamp),
                "error": tried.get(id).and_then(|t| t.1.clone()),
                "unknown_zones": k.map(|k| k.feed.unknown_zones.clone()).unwrap_or_default(),
            })
        })
        .collect();
    Ok(json!(out))
}

#[derive(Deserialize)]
struct SetP {
    /// None: a new one.
    #[serde(default)]
    id: Option<String>,
    name: String,
    /// None or empty: the one it has.
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    color: String,
    #[serde(default)]
    meetings: bool,
    #[serde(default = "yes")]
    on: bool,
}

fn yes() -> bool {
    true
}

fn save(v: &Vault, values: serde_json::Map<String, Value>) -> Result<()> {
    crate::rpc::dispatch(v, "config.set", json!({ "values": values }))
        .map(|_| ())
        .map_err(|e| Error::Invalid(e.message))
}

fn set(v: &Vault, p: SetP) -> Result<Value> {
    let bad = |m: &str| Error::Invalid(m.to_string());
    let all = configured(&v.config()).map_err(Error::Invalid)?;
    let name = p.name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(bad("the calendar needs a name"));
    }
    let id = match &p.id {
        Some(id) if all.contains_key(id) => id.clone(),
        Some(_) => return Err(bad("there is no such calendar any more")),
        None => {
            let slug: String = name
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect();
            let slug = slug
                .split('-')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            let base = if slug.is_empty() {
                "calendar".into()
            } else {
                slug
            };
            let mut id = base.clone();
            let mut n = 2;
            while all.contains_key(&id) {
                id = format!("{base}-{n}");
                n += 1;
            }
            id
        }
    };
    let address = p
        .address
        .as_deref()
        .map(str::trim)
        .filter(|a| !a.is_empty());
    let got = match address {
        // An address that does not work is said at once, and nothing is changed.
        Some(a) => match fetch(a, None).map_err(Error::Invalid)? {
            Fetched::New(c) => {
                let here = *v.calendars.here.lock();
                let feed = Feed::parse(&c.text, here).map_err(Error::Invalid)?;
                Some((c, feed))
            }
            Fetched::Same => None,
        },
        None if p.id.is_none() => return Err(bad("the calendar needs its address")),
        None => None,
    };
    let mut values = serde_json::Map::new();
    let mut put = |k: &str, x: Value| {
        values.insert(format!("plugins.timeline.calendars.{id}.{k}"), x);
    };
    put("name", json!(name));
    put("color", json!(p.color.trim()));
    put("meetings", json!(p.meetings));
    put("on", json!(p.on));
    if let Some(a) = address {
        put("address", json!(a));
    }
    save(v, values)?;
    if let Some((copy, feed)) = got {
        let error = keep(v, &id, copy, feed);
        v.calendars
            .tried
            .lock()
            .insert(id.clone(), (Utc::now(), error));
        on_config(v);
    }
    Ok(json!({ "id": id, "calendars": list(v)? }))
}

fn remove(v: &Vault, id: &str) -> Result<Value> {
    if !valid(id)
        || !configured(&v.config())
            .map_err(Error::Invalid)?
            .contains_key(id)
    {
        return Err(Error::Invalid("there is no such calendar any more".into()));
    }
    let mut values = serde_json::Map::new();
    values.insert(format!("plugins.timeline.calendars.{id}"), Value::Null);
    save(v, values)?;
    v.calendars.tried.lock().remove(id);
    if let Some(d) = folder(v) {
        let _ = std::fs::remove_file(d.join(format!("{id}.json")));
    }
    list(v)
}

pub fn dispatch(v: &Vault, method: &str, p: Value) -> Result<Value> {
    fn params<T: serde::de::DeserializeOwned>(p: Value) -> Result<T> {
        serde_json::from_value(p).map_err(|e| Error::Invalid(e.to_string()))
    }
    #[derive(Deserialize)]
    struct IdP {
        id: String,
    }
    #[derive(Deserialize)]
    struct SyncP {
        #[serde(default)]
        force: bool,
    }
    match method {
        "calendars.list" => list(v),
        "calendars.sync" => {
            sync(v, params::<SyncP>(p)?.force)?;
            list(v)
        }
        "calendars.set" => set(v, params(p)?),
        "calendars.remove" => remove(v, &params::<IdP>(p)?.id),
        "calendars.import" => super::files::import(v, params(p)?),
        "calendars.export" => super::files::export(v, params(p)?),
        _ => Err(Error::Invalid(format!("unknown method {method}"))),
    }
}
