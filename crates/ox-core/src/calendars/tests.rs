use super::ics::{Feed, Occurrence};
use super::{days_of, words};
use crate::eventedit::{self, Scope, Update, Which};
use crate::events::{self, Item, Kind};
use crate::vault::Vault;
use chrono::NaiveDate;
use chrono_tz::Tz;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

const BERLIN: Tz = chrono_tz::Europe::Berlin;

fn d(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

fn cal(events: &str) -> String {
    format!("BEGIN:VCALENDAR\nVERSION:2.0\nX-WR-CALNAME:Work\n{events}\nEND:VCALENDAR\n")
        .replace('\n', "\r\n")
}

fn ev(lines: &str) -> String {
    format!("BEGIN:VEVENT\n{}\nEND:VEVENT", lines.trim())
}

/// `title date start-end`, for each event on some days.
fn on(f: &Feed, from: &str, to: &str) -> Vec<String> {
    f.on(d(from), d(to))
        .iter()
        .map(|o: &Occurrence| {
            let t = &f.events[o.event].title;
            if o.all_day {
                format!("{t} {}..{}", o.start.date(), o.last_day())
            } else {
                format!(
                    "{t} {}-{}",
                    o.start.format("%Y-%m-%d %H:%M"),
                    o.end.format("%H:%M")
                )
            }
        })
        .collect()
}

fn feed(events: &str) -> Feed {
    Feed::parse(&cal(events), Some(BERLIN)).unwrap()
}

#[test]
fn times_come_from_their_zones() {
    let f = feed(&[
        ev("UID:1\nSUMMARY:In UTC\nDTSTART:20270112T130000Z\nDTEND:20270112T140000Z"),
        ev("UID:2\nSUMMARY:Named\nDTSTART;TZID=America/New_York:20270112T090000\nDURATION:PT1H30M"),
        ev("UID:3\nSUMMARY:Anywhere\nDTSTART:20270112T080000\nDTEND:20270112T081500"),
        ev("UID:4\nSUMMARY:A fair\nDTSTART;VALUE=DATE:20270112\nDTEND;VALUE=DATE:20270114"),
        ev("UID:5\nSUMMARY:A path\nDTSTART;TZID=\"/example.org/2005/Europe/London\":20270112T150000\nDTEND;TZID=Europe/London:20270112T160000"),
    ].join("\n"));
    assert_eq!(
        on(&f, "2027-01-12", "2027-01-12"),
        [
            "A fair 2027-01-12..2027-01-13",
            "Anywhere 2027-01-12 08:00-08:15",
            "In UTC 2027-01-12 14:00-15:00",
            "Named 2027-01-12 15:00-16:30",
            "A path 2027-01-12 16:00-17:00",
        ]
    );
    assert_eq!(
        on(&f, "2027-01-13", "2027-01-13"),
        ["A fair 2027-01-12..2027-01-13"]
    );
    assert!(on(&f, "2027-01-14", "2027-01-14").is_empty());
    assert_eq!(f.name.as_deref(), Some("Work"));
}

/// As Outlook writes its zones: a name of Windows' and rules that begin in 1601.
const OUTLOOK_ZONE: &str = "BEGIN:VTIMEZONE\nTZID:Eastern Standard Time\nBEGIN:STANDARD\nDTSTART:16010101T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=1SU;BYMONTH=11\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:16010101T020000\nTZOFFSETFROM:-0500\nTZOFFSETTO:-0400\nRRULE:FREQ=YEARLY;INTERVAL=1;BYDAY=2SU;BYMONTH=3\nEND:DAYLIGHT\nEND:VTIMEZONE";

#[test]
fn outlooks_zones_and_the_weeks_between_two_clock_changes() {
    let weekly = ev(
        "UID:w\nSUMMARY:Sync\nDTSTART;TZID=Eastern Standard Time:20270302T090000\nDTEND;TZID=Eastern Standard Time:20270302T093000\nRRULE:FREQ=WEEKLY;BYDAY=TU;UNTIL=20270406T130000Z",
    );
    let f = feed(&format!("{OUTLOOK_ZONE}\n{weekly}"));
    assert!(f.unknown_zones.is_empty());
    // America changes on 14 March 2027, Europe on the 28th.
    assert_eq!(
        on(&f, "2027-03-01", "2027-04-30"),
        [
            "Sync 2027-03-02 15:00-15:30",
            "Sync 2027-03-09 15:00-15:30",
            "Sync 2027-03-16 14:00-14:30",
            "Sync 2027-03-23 14:00-14:30",
            "Sync 2027-03-30 15:00-15:30",
            "Sync 2027-04-06 15:00-15:30",
        ]
    );
    assert_eq!(f.events[0].repeat.as_deref(), Some("every week on Tuesday"));
    // A zone nobody describes is said, and its times are read as they stand.
    let f = feed(&ev(
        "UID:x\nSUMMARY:X\nDTSTART;TZID=Mars Time:20270302T090000",
    ));
    assert_eq!(f.unknown_zones, ["Mars Time"]);
    assert_eq!(
        on(&f, "2027-03-02", "2027-03-02"),
        ["X 2027-03-02 09:00-09:00"]
    );
}

const STANDUP: &str = "UID:s\nSUMMARY:Stand-up\nDTSTART;TZID=Europe/Berlin:20270104T090000\nDTEND;TZID=Europe/Berlin:20270104T091500";

#[test]
fn days_left_out_moved_called_off_and_added() {
    let f = feed(&[
        ev(&format!("{STANDUP}\nRRULE:FREQ=DAILY;COUNT=6\nRDATE;TZID=Europe/Berlin:20270115T100000\nEXDATE;TZID=Europe/Berlin:20270105T090000")),
        ev("UID:s\nRECURRENCE-ID;TZID=Europe/Berlin:20270106T090000\nSUMMARY:Stand-up, late\nDTSTART;TZID=Europe/Berlin:20270107T140000\nDTEND;TZID=Europe/Berlin:20270107T141500"),
        // In UTC, as Google names them.
        ev("UID:s\nRECURRENCE-ID:20270108T080000Z\nSTATUS:CANCELLED\nSUMMARY:Stand-up\nDTSTART:20270108T080000Z"),
    ].join("\n"));
    assert_eq!(
        on(&f, "2027-01-01", "2027-01-31"),
        [
            "Stand-up 2027-01-04 09:00-09:15",
            "Stand-up 2027-01-07 09:00-09:15",
            "Stand-up, late 2027-01-07 14:00-14:15",
            "Stand-up 2027-01-09 09:00-09:15",
            "Stand-up 2027-01-15 10:00-10:15",
        ]
    );
    assert!(f.holds("s", Some(d("2027-01-06"))));
    assert!(!f.holds("s", Some(d("2027-01-08"))));
    assert!(!f.holds("s", Some(d("2027-01-05"))));
    assert!(!f.holds("t", None));
}

#[test]
fn text_is_unfolded_and_what_is_no_calendar_says_so() {
    let f = feed(&ev(
        "UID:1\nSUMMARY;LANGUAGE=en:Budget\\, plans\\; and\n  more\nLOCATION:Room 4\\nupstairs\nDESCRIPTION:One\\nTwo\nURL:javascript:alert(1)\nDTSTART:20270112T130000Z\nBEGIN:VALARM\nTRIGGER:-PT15M\nDESCRIPTION:Not this\nEND:VALARM",
    ));
    let e = &f.events[0];
    assert_eq!(e.title, "Budget, plans; and more");
    assert_eq!(e.location.as_deref(), Some("Room 4 upstairs"));
    assert_eq!(e.description.as_deref(), Some("One\nTwo"));
    assert_eq!(e.url, None);
    let bad = |t: &str| Feed::parse(t, None).err().unwrap();
    assert!(bad("<!doctype html><p>Sign in").contains("web page"));
    assert!(bad("hello").contains("not a calendar"));
    let whole = cal(&ev("UID:1\nDTSTART:20270112"));
    assert!(bad(&whole[..whole.len() - 20]).contains("cut short"));
    assert!(Feed::parse(&"BEGIN:X\n".repeat(100_000), None).is_err());
}

#[test]
fn rules_that_make_no_sense_do_no_harm() {
    for r in [
        "FREQ=SECONDLY",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30",
        "FREQ=WEEKLY;INTERVAL=0",
        "FREQ=WEEKLY;BYDAY=XX",
        "nonsense",
        "FREQ=DAILY;UNTIL=20200101T000000Z",
    ] {
        let f = feed(&ev(&format!("{STANDUP}\nRRULE:{r}")));
        assert_eq!(
            on(&f, "2027-01-04", "2027-01-10"),
            ["Stand-up 2027-01-04 09:00-09:15"],
            "{r}"
        );
    }
    let f = feed(&ev(
        "UID:1\nSUMMARY:Long\nDTSTART:20270112T130000Z\nDURATION:P99999999W",
    ));
    assert_eq!(f.on(d("2027-01-13"), d("2027-01-13")).len(), 1);
}

#[test]
fn rules_in_words_and_back() {
    let tue = d("2027-01-05");
    let say = |r: &str, s: &str| words(r, d(s)).map(|w| w.repeat);
    for (rule, start, want) in [
        ("FREQ=DAILY", "2027-01-05", Some("every day")),
        (
            "RRULE:FREQ=DAILY;INTERVAL=3",
            "2027-01-05",
            Some("every 3 days"),
        ),
        ("FREQ=WEEKLY", "2027-01-05", Some("every week on Tuesday")),
        (
            "FREQ=WEEKLY;WKST=SU;BYDAY=TU,TH",
            "2027-01-05",
            Some("every week on Tuesday and Thursday"),
        ),
        (
            "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH",
            "2027-01-05",
            Some("every 2 weeks on Tuesday and Thursday"),
        ),
        // A week from Sunday to Saturday is another fortnight.
        (
            "FREQ=WEEKLY;INTERVAL=2;WKST=SU;BYDAY=SU,TU",
            "2027-01-05",
            None,
        ),
        (
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR",
            "2027-01-05",
            Some("every weekday"),
        ),
        (
            "FREQ=MONTHLY;BYDAY=1TU",
            "2027-01-05",
            Some("every month on the first Tuesday"),
        ),
        (
            "FREQ=MONTHLY;BYDAY=TU;BYSETPOS=1",
            "2027-01-05",
            Some("every month on the first Tuesday"),
        ),
        (
            "FREQ=MONTHLY;BYDAY=-1FR",
            "2027-01-29",
            Some("every month on the last Friday"),
        ),
        (
            "FREQ=MONTHLY;BYMONTHDAY=5",
            "2027-01-05",
            Some("every month on the 5th"),
        ),
        (
            "FREQ=MONTHLY;BYMONTHDAY=-1",
            "2027-01-31",
            Some("every month on the last"),
        ),
        // Only the months that have one, which Ox's words do not say.
        ("FREQ=MONTHLY;BYMONTHDAY=31", "2027-01-31", None),
        ("FREQ=YEARLY", "2027-01-05", Some("every year")),
        ("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", "2026-11-26", None),
        ("FREQ=WEEKLY;BYHOUR=9,15", "2027-01-05", None),
    ] {
        assert_eq!(say(rule, start).as_deref(), want, "{rule}");
    }
    let w = words("FREQ=WEEKLY;COUNT=3", tue).unwrap();
    assert_eq!(w.until, Some(d("2027-01-19")));
    let w = words("FREQ=WEEKLY;UNTIL=20270118T225959Z", tue).unwrap();
    assert_eq!(w.until, Some(d("2027-01-18")));
    // A start the rule does not give: its first day is the one after.
    assert_eq!(
        words("FREQ=WEEKLY;BYDAY=FR", tue).unwrap().first,
        d("2027-01-08")
    );

    for (repeat, first) in [
        ("every day", "2027-01-05"),
        ("every 2 weeks", "2027-01-05"),
        ("every monday and thursday", "2027-01-04"),
        ("every weekday", "2027-01-05"),
        ("every month", "2027-01-31"),
        ("every month on the 30th", "2027-01-30"),
        ("every month on the last", "2027-01-31"),
        ("every 3 months on the last Friday", "2027-01-29"),
        ("every month on the first Monday", "2027-01-04"),
        ("every year", "2027-01-05"),
    ] {
        let r = super::rules::rule_of(repeat, d(first));
        assert!(r.is_some(), "{repeat}");
        let far = d("2031-01-01");
        assert_eq!(
            days_of(&r.unwrap(), d(first), d(first), far).unwrap(),
            events::rule_days(repeat, d(first), d(first), far),
            "{repeat}"
        );
    }
    // The first day is not one of the rule's: it is written out by its days instead.
    assert_eq!(super::rules::rule_of("every week on Friday", tue), None);
}

// ---------------------------------------------------------------------------------------------
// In a vault

/// What the pretend server answers, and the requests it had.
#[derive(Default)]
struct Served {
    status: u16,
    body: String,
    etag: Option<String>,
    asked: Vec<String>,
}

fn serve() -> (String, Arc<Mutex<Served>>) {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}/secret-token/basic.ics", l.local_addr().unwrap());
    let state = Arc::new(Mutex::new(Served {
        status: 200,
        ..Default::default()
    }));
    let s = state.clone();
    std::thread::spawn(move || {
        for c in l.incoming() {
            let mut c = c.unwrap();
            let mut buf = vec![0; 8192];
            let mut n = 0;
            while !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
                match c.read(&mut buf[n..]) {
                    Ok(0) | Err(_) => break,
                    Ok(k) => n += k,
                }
            }
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            let mut s = s.lock().unwrap();
            let same = s
                .etag
                .as_ref()
                .is_some_and(|e| req.contains(&format!("if-none-match: {e}")));
            s.asked.push(req);
            let (status, body) = if same {
                (304, "")
            } else {
                (s.status, s.body.as_str())
            };
            let etag = s
                .etag
                .as_ref()
                .map_or(String::new(), |e| format!("ETag: {e}\r\n"));
            let _ = write!(
                c,
                "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{etag}Connection: close\r\n\r\n{body}",
                body.len()
            );
        }
    });
    (at, state)
}

fn vault(files: &[(&str, &str)]) -> (tempfile::TempDir, tempfile::TempDir, Arc<Vault>) {
    let dir = tempfile::tempdir().unwrap();
    let mut all = vec![(".ox/config.toml", "[daily]\nfolder = \"Daily\"\n")];
    all.extend(files);
    for (p, t) in all {
        let abs = dir.path().join(p);
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(abs, t).unwrap();
    }
    let dev = tempfile::tempdir().unwrap();
    let v = Vault::open(dir.path()).unwrap();
    *v.calendars.here.lock() = Some(BERLIN);
    v.set_computer_dir(Some(dev.path().to_path_buf()));
    (dir, dev, v)
}

fn call(v: &Vault, m: &str, p: Value) -> Value {
    crate::rpc::dispatch(v, m, p).unwrap_or_else(|e| panic!("{m}: {}", e.message))
}

fn fails(v: &Vault, m: &str, p: Value) -> String {
    crate::rpc::dispatch(v, m, p).unwrap_err().message
}

fn list(v: &Vault, from: &str, to: &str) -> Vec<Item> {
    events::list(&v.index(), &v.config(), d(from), d(to))
}

fn which(i: &Item) -> Which {
    Which {
        path: i.path.clone(),
        line: i.line,
        raw: i.raw.clone(),
        kind: i.kind,
        day: i.day,
    }
}

fn review() -> String {
    cal(&[
        ev("UID:r\nSUMMARY:Review [Q1] #team\nLOCATION:Room 4\nDTSTART;TZID=Europe/Berlin:20270105T140000\nDTEND;TZID=Europe/Berlin:20270105T150000\nRRULE:FREQ=WEEKLY;BYDAY=TU"),
        ev("UID:o\nSUMMARY:One-off\nDTSTART:20270113T090000Z\nDTEND:20270113T100000Z"),
    ].join("\n"))
}

#[test]
fn a_calendar_is_fetched_kept_on_the_device_and_shown() {
    let (dir, dev, v) = vault(&[]);
    let (at, web) = serve();
    web.lock().unwrap().body = "<html>".into();
    let e = fails(
        &v,
        "calendars.set",
        json!({ "name": "My work", "address": at }),
    );
    assert!(e.contains("web page") && !e.contains("secret-token"), "{e}");
    assert!(
        call(&v, "calendars.list", json!({}))
            .as_array()
            .unwrap()
            .is_empty()
    );

    web.lock().unwrap().body = review();
    web.lock().unwrap().etag = Some("\"one\"".into());
    let r = call(
        &v,
        "calendars.set",
        json!({ "name": "My work", "address": at, "color": "#2a9d8f" }),
    );
    assert_eq!(r["id"], "my-work");
    assert_eq!(r["calendars"][0]["events"], 2);
    assert!(!r.to_string().contains("secret-token"));
    let all = list(&v, "2027-01-11", "2027-01-17");
    assert_eq!(all.len(), 2);
    let i = &all[0];
    assert_eq!(
        (i.kind, i.path.as_str()),
        (Kind::Calendar, "calendar:my-work")
    );
    assert_eq!(
        (i.start.as_deref(), i.end.as_deref()),
        (Some("14:00"), Some("15:00"))
    );
    assert_eq!(i.color.as_deref(), Some("#2a9d8f"));
    assert_eq!(i.location.as_deref(), Some("Room 4"));

    // Neither the address nor the copy is in the vault.
    for f in walkdir::WalkDir::new(dir.path()).into_iter().flatten() {
        if f.file_type().is_file() {
            let t = String::from_utf8_lossy(&std::fs::read(f.path()).unwrap()).into_owned();
            assert!(
                !t.contains("secret-token") && !t.contains("Review"),
                "{:?}",
                f.path()
            );
        }
    }
    let copy = dev.path().join("calendars/my-work.json");
    assert!(
        !std::fs::read_to_string(&copy)
            .unwrap()
            .contains("secret-token")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(copy.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }

    // The same as before is not sent again; and lately fetched, it is not asked for at all.
    call(&v, "calendars.sync", json!({ "force": true }));
    let asked = |w: &Mutex<Served>| w.lock().unwrap().asked.len();
    let n = asked(&web);
    assert!(web.lock().unwrap().asked[n - 1].contains("if-none-match: \"one\""));
    call(&v, "calendars.sync", json!({}));
    assert_eq!(asked(&web), n);
    assert_eq!(list(&v, "2027-01-11", "2027-01-17").len(), 2);

    // Refused: what there was stays, and it says why.
    {
        let mut w = web.lock().unwrap();
        w.etag = None;
        w.status = 403;
    }
    let r = call(&v, "calendars.sync", json!({ "force": true }));
    assert!(r[0]["error"].as_str().unwrap().contains("refuses"));
    assert_eq!(list(&v, "2027-01-11", "2027-01-17").len(), 2);

    // Opened again, offline.
    let v2 = Vault::open(dir.path()).unwrap();
    v2.set_computer_dir(Some(dev.path().to_path_buf()));
    assert_eq!(list(&v2, "2027-01-11", "2027-01-17").len(), 2);

    // Its options, without the address said again; off, then out.
    call(
        &v,
        "calendars.set",
        json!({ "id": "my-work", "name": "Work", "on": false }),
    );
    assert!(list(&v, "2027-01-11", "2027-01-17").is_empty());
    call(
        &v,
        "calendars.set",
        json!({ "id": "my-work", "name": "Work", "meetings": true }),
    );
    assert_eq!(list(&v, "2027-01-11", "2027-01-17").len(), 2);
    call(&v, "calendars.remove", json!({ "id": "my-work" }));
    assert!(list(&v, "2027-01-11", "2027-01-17").is_empty() && !copy.exists());
    assert!(
        !std::fs::read_to_string(dev.path().join("device.toml"))
            .unwrap()
            .contains("secret-token")
    );
}

#[test]
fn an_address_in_the_vault_is_ignored() {
    let (_d, _dev, v) = vault(&[(
        ".ox/config.toml",
        "[plugins.timeline.calendars.x]\nname = \"X\"\naddress = \"https://example.org/x.ics\"\n",
    )]);
    assert!(
        call(&v, "calendars.list", json!({}))
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        v.config_warnings()
            .iter()
            .any(|w| w.contains("plugins.timeline.calendars"))
    );
}

/// A vault with that calendar in it.
fn with_calendar(
    files: &[(&str, &str)],
    more: Value,
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    Arc<Vault>,
    Arc<Mutex<Served>>,
) {
    let (dir, dev, v) = vault(files);
    let (at, web) = serve();
    web.lock().unwrap().body = review();
    let mut p = json!({ "name": "Work", "address": at });
    for (k, x) in more.as_object().unwrap() {
        p[k] = x.clone();
    }
    call(&v, "calendars.set", p);
    (dir, dev, v, web)
}

#[test]
fn a_subscribed_event_is_only_read() {
    let (_d, _dev, v, _w) = with_calendar(&[], json!({}));
    let i = &list(&v, "2027-01-12", "2027-01-12")[0];
    let e = eventedit::update(
        &v,
        &Update {
            which: which(i),
            scope: Scope::All,
            set: Default::default(),
            delete: true,
        },
    );
    assert!(e.unwrap_err().to_string().contains("only reads"));
    // Filters, and a calendar switched off in a view or a block.
    let ask = |s: &str| {
        let r = call(
            &v,
            "calendar.query",
            json!({ "source": s, "from": "2027-01-11", "to": "2027-01-17" }),
        );
        r["events"].as_array().unwrap().len()
    };
    assert_eq!(ask(""), 2);
    assert_eq!(ask("description includes review"), 1);
    assert_eq!(ask("hide calendar Work"), 0);
    assert_eq!(ask("hide calendar work\nshow events"), 0);
    assert_eq!(ask("hide calendars"), 0);
}

#[test]
fn a_note_from_a_subscribed_event_goes_with_it() {
    let (_d, _dev, v, web) = with_calendar(&[], json!({}));
    let i = list(&v, "2027-01-12", "2027-01-12").remove(0);
    let done = eventedit::from_calendar(&v, &which(&i)).unwrap();
    assert_eq!(
        done.path,
        "Events/2027-01-12 Review (Q1).md".replace(['(', ')'], ""),
        "{done:?}"
    );
    let t = v.read(&done.path).unwrap().content;
    for l in [
        "startTime:",
        "location: Room 4",
        "icsUid: r",
        "icsDay: 2027-01-12",
    ] {
        assert!(t.contains(l), "{l} in\n{t}");
    }
    // Shown once, by the calendar, with the note as its notes; the next week's has none.
    let all = list(&v, "2027-01-12", "2027-01-19");
    let mine: Vec<_> = all
        .iter()
        .filter(|i| i.title.starts_with("Review"))
        .collect();
    assert_eq!(mine.len(), 2);
    assert_eq!(mine[0].kind, Kind::Calendar);
    assert_eq!(mine[0].notes.as_ref().unwrap().path, done.path);
    assert!(mine[1].notes.is_none());
    // Asked for again, it is the same note; and so are its notes.
    assert_eq!(
        eventedit::from_calendar(&v, &which(&i)).unwrap().path,
        done.path
    );
    assert_eq!(
        eventedit::take_notes(&v, &which(&i)).unwrap().path,
        done.path
    );

    // Moved in Outlook, the note goes along; called off there, the note is an event by itself.
    let moved = ev(
        "UID:r\nRECURRENCE-ID;TZID=Europe/Berlin:20270112T140000\nSUMMARY:Review\nDTSTART;TZID=Europe/Berlin:20270114T100000\nDTEND;TZID=Europe/Berlin:20270114T110000",
    );
    let with = |e: &str| {
        review().replace(
            "END:VCALENDAR",
            &format!("{}\r\nEND:VCALENDAR", e.replace('\n', "\r\n")),
        )
    };
    web.lock().unwrap().body = with(&moved);
    call(&v, "calendars.sync", json!({ "force": true }));
    assert!(list(&v, "2027-01-12", "2027-01-12").is_empty());
    let there = list(&v, "2027-01-14", "2027-01-14").remove(0);
    assert_eq!(there.notes.unwrap().path, done.path);
    web.lock().unwrap().body = with(&moved.replace("SUMMARY:Review", "STATUS:CANCELLED"));
    call(&v, "calendars.sync", json!({ "force": true }));
    assert!(list(&v, "2027-01-14", "2027-01-14").is_empty());
    let own = list(&v, "2027-01-12", "2027-01-12").remove(0);
    assert_eq!((own.kind, own.path), (Kind::Note, done.path));
}

#[test]
fn a_section_and_the_templates_know_the_meetings_of_a_calendar() {
    let daily = (
        "Daily/2027-01-19.md",
        "# Tuesday\n\n## Review Q1\n\nSlates.\n",
    );
    let tpl = "# Day\n\n{{meetings}}\n";
    let (_d, _dev, v, _w) = with_calendar(&[daily, ("Templates/Day.md", tpl)], json!({}));
    let i = list(&v, "2027-01-12", "2027-01-12").remove(0);
    let done = eventedit::take_notes(&v, &which(&i)).unwrap();
    assert_eq!(done.path, "Daily/2027-01-12.md");
    let t = v.read(&done.path).unwrap().content;
    assert!(t.contains("## Review [Q1]\n"), "{t}");
    let n = list(&v, "2027-01-12", "2027-01-12")
        .remove(0)
        .notes
        .unwrap();
    assert_eq!(
        (n.path.as_str(), n.line),
        ("Daily/2027-01-12.md", done.line)
    );

    // Off by default; on, its meetings are in the template and in `events()`.
    let fill = |text: &str| {
        v.create("Templates/T.md", text).ok();
        let t = v.render_template("Templates/T.md", "x", d("2027-01-26"), "x.md", false);
        v.trash("Templates/T.md").unwrap();
        t.unwrap()
    };
    let j = "---\nox-template: jinja\n---\n{% for e in events() %}{{ e.title }}|{{ e.notes }}|{{ e.calendar }}|{{ e.link }};{% endfor %}";
    assert!(!fill(tpl).contains("Review"));
    // The work log has every event, whatever that switch says.
    assert_eq!(fill("{{worklog}}\n"), "- 14:00 - 15:00 - Review [Q1]\n");
    assert_eq!(fill("a\n{{worklog:15:00-18:00}}\n"), "a\n");
    let hours = json!({ "values": { "plugins.timeline.work_start": "15:00" } });
    call(&v, "config.set", hours);
    assert_eq!(fill("a\n{{worklog}}\n"), "a\n");
    assert!(fill(j).contains("Review [Q1]|False|Work|;"), "{}", fill(j));
    call(
        &v,
        "calendars.set",
        json!({ "id": "work", "name": "Work", "meetings": true }),
    );
    assert!(fill(tpl).contains("## Review [Q1]\n"), "{}", fill(tpl));
    assert!(fill(j).contains("|True|"));
}

const GYM: &str = "---\ntitle: Gym\ntype: rrule\nrrule: FREQ=WEEKLY;BYDAY=MO;COUNT=4\nstartDate: 2027-01-04\nstartTime: \"18:00\"\nendTime: \"19:00\"\nskipDates: [2027-01-11]\n---\nLegs.\n";
const THANKS: &str = "---\ntitle: Thanks\ntype: rrule\nrrule: |-\n  DTSTART:20261126T120000Z\n  RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH\nstartDate: 2026-11-26\nstartTime: \"12:00\"\n---\n";

#[test]
fn full_calendars_rrule_notes() {
    let (_d, _dev, v) = vault(&[("Gym.md", GYM), ("Thanks.md", THANKS)]);
    let days = |from: &str, to: &str| -> Vec<String> {
        list(&v, from, to)
            .iter()
            .map(|i| format!("{} {}", i.title, i.day))
            .collect()
    };
    assert_eq!(
        days("2027-01-01", "2027-03-01"),
        ["Gym 2027-01-04", "Gym 2027-01-18", "Gym 2027-01-25"]
    );
    assert_eq!(
        days("2027-11-01", "2028-12-01"),
        ["Thanks 2027-11-25", "Thanks 2028-11-23"]
    );
    let change = |i: &Item, scope, set: Value| {
        eventedit::update(
            &v,
            &Update {
                which: which(i),
                scope,
                set: serde_json::from_value(set).unwrap(),
                delete: false,
            },
        )
    };
    // One with words is written in them once its days change.
    let i = list(&v, "2027-01-18", "2027-01-18").remove(0);
    change(&i, Scope::All, json!({ "date": "2027-01-19" })).unwrap();
    let t = v.read("Gym.md").unwrap().content;
    assert!(
        t.contains("repeat: every week on Tuesday") && !t.contains("rrule"),
        "{t}"
    );
    assert_eq!(
        days("2027-01-01", "2027-03-01"),
        ["Gym 2027-01-05", "Gym 2027-01-19", "Gym 2027-01-26"]
    );
    // One without: a day alone, its time, but not its days.
    let i = list(&v, "2027-11-25", "2027-11-25").remove(0);
    assert!(
        change(&i, Scope::All, json!({ "date": "2027-11-26" }))
            .unwrap_err()
            .to_string()
            .contains("no words")
    );
    change(&i, Scope::All, json!({ "start": "13:00" })).unwrap();
    change(&i, Scope::This, json!({ "date": "2027-11-26" })).unwrap();
    assert_eq!(
        days("2027-11-01", "2028-12-01"),
        ["Thanks 2027-11-26", "Thanks 2028-11-23"]
    );
    assert!(
        v.read("Thanks.md")
            .unwrap()
            .content
            .contains("FREQ=YEARLY;BYMONTH=11;BYDAY=4TH")
    );
}

// ---------------------------------------------------------------------------------------------
// Files

fn invite() -> String {
    cal(&[
        ev("UID:a\nSUMMARY:Kick-off [x:: 1]\nLOCATION:Hall [2]\nDTSTART:20270201T090000Z\nDTEND:20270201T100000Z"),
        ev("UID:b\nSUMMARY:Holiday\nDTSTART;VALUE=DATE:20270208\nDTEND;VALUE=DATE:20270213"),
        ev("UID:c\nSUMMARY:Sync\nDTSTART;TZID=Europe/Berlin:20270202T140000\nDTEND;TZID=Europe/Berlin:20270202T150000\nRRULE:FREQ=WEEKLY;COUNT=5\nEXDATE;TZID=Europe/Berlin:20270209T140000"),
        ev("UID:c\nRECURRENCE-ID;TZID=Europe/Berlin:20270216T140000\nSUMMARY:Sync\nDTSTART;TZID=Europe/Berlin:20270217T080000\nDTEND;TZID=Europe/Berlin:20270217T090000"),
        ev("UID:d\nSUMMARY:Thanks\nDTSTART;TZID=Europe/Berlin:20271125T120000\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=4TH"),
        // Monday evening there is Tuesday here.
        ev("UID:e\nSUMMARY:Far call\nDTSTART;TZID=America/Los_Angeles:20270201T180000\nDTEND;TZID=America/Los_Angeles:20270201T190000\nRRULE:FREQ=WEEKLY;BYDAY=MO"),
    ].join("\n"))
}

#[test]
fn a_file_is_imported_as_lines_or_notes_once() {
    let (_d, _dev, v) = vault(&[]);
    let ask = call(
        &v,
        "calendars.import",
        json!({ "text": invite(), "dry_run": true }),
    );
    assert_eq!(
        (&ask["events"], &ask["there"], &ask["need_notes"]),
        (&json!(6), &json!(0), &json!(1))
    );
    assert!(v.index().files.is_empty());
    let done = call(
        &v,
        "calendars.import",
        json!({ "text": invite(), "note": "Imported" }),
    );
    let t = v.read("Imported.md").unwrap().content;
    assert_eq!(
        t,
        "# Imported\n\n- Kick-off (x: 1) [date:: 2027-02-01] [startTime:: 10:00] [endTime:: 11:00] [location:: Hall 2]\n\
         - Far call [repeat:: every week on Tuesday] [date:: 2027-02-02] [startTime:: 03:00] [endTime:: 04:00]\n\
         - Sync [repeat:: every week on Tuesday] [date:: 2027-02-02] [startTime:: 14:00] [endTime:: 15:00] [endRecur:: 2027-03-02] [skipDates:: 2027-02-09, 2027-02-16]\n\
         - Holiday [date:: 2027-02-08] [endDate:: 2027-02-12] [allDay:: true]\n\
         - Sync [date:: 2027-02-17] [startTime:: 08:00] [endTime:: 09:00]\n"
    );
    let k = list(&v, "2027-02-01", "2027-02-01").remove(0);
    assert_eq!(
        (k.title.as_str(), k.location.as_deref()),
        ("Kick-off (x: 1)", Some("Hall 2"))
    );
    // What no words say is a note, in Full Calendar's keys.
    assert_eq!(done["also_created"], json!(["Imported.md"]));
    assert_eq!(list(&v, "2028-11-23", "2028-11-23")[0].kind, Kind::Note);
    // A second time there is nothing new.
    let ask = call(
        &v,
        "calendars.import",
        json!({ "text": invite(), "dry_run": true }),
    );
    assert_eq!((&ask["events"], &ask["there"]), (&json!(0), &json!(6)));
    assert!(
        fails(&v, "calendars.import", json!({ "text": invite() })).contains("nothing to import")
    );

    let (_d, _dev, v) = vault(&[]);
    let done = call(&v, "calendars.import", json!({ "text": invite() }));
    assert_eq!(done["also_created"].as_array().unwrap().len(), 5);
    assert_eq!(v.index().files.len(), 6);
    assert_eq!(list(&v, "2027-02-23", "2027-02-23").len(), 2);
}

#[test]
fn what_is_exported_reads_back_the_same() {
    let files = [
        (
            "Meetings.md",
            "# Meetings\n\n- Weekly sync, all #work [repeat:: every week on Tuesday] [date:: 2027-01-05] [startTime:: 14:00] [endTime:: 15:00] [skipDates:: 2027-01-12] [endRecur:: 2027-12-28]\n- Pay day [repeat:: every month] [date:: 2027-01-31] [allDay:: true]\n- Odd [repeat:: every week on Friday] [date:: 2027-01-05] [startTime:: 08:00]\n- Dentist; again [date:: 2027-07-12] [startTime:: 23:30] [endTime:: 00:30] [location:: High Street 1, back door]\n- Fair [date:: 2027-02-03] [endDate:: 2027-02-05] [allDay:: true]\n",
        ),
        (
            "Daily/2027-01-19.md",
            "# T\n\n## Weekly sync, all\n\n```meta\nstartTime: \"14:30\"\nendTime: \"16:00\"\n```\n\nLate.\n",
        ),
        ("Thanks.md", THANKS),
        ("Plain.md", "- [ ] 09:00 A task ⏳ 2027-01-12\n"),
    ];
    let (_d, _dev, v, _w) = with_calendar(&files, json!({}));
    let (text, n) = super::files::write(&v, None);
    assert_eq!(n, 6, "{text}");
    assert!(
        !text.contains("Review"),
        "a subscribed calendar is not exported:\n{text}"
    );
    assert!(text.split("\r\n").all(|l| l.len() <= 75), "{text}");
    assert!(text.contains("RRULE:FREQ=MONTHLY;BYMONTHDAY=28,29,30,31;BYSETPOS=-1"));
    assert!(text.contains("TZID:Europe/Berlin") && text.contains("BYMONTH=3;BYDAY=-1SU"));
    // Read elsewhere, and in another zone, by the file's own description of this one.
    let renamed = text.replace("Europe/Berlin", "Somewhere");
    let f = Feed::parse(&renamed, Some(BERLIN)).unwrap();
    assert!(f.unknown_zones.is_empty());
    let mine: Vec<String> = list(&v, "2027-01-01", "2028-12-01")
        .iter()
        .filter(|i| i.kind != Kind::Calendar)
        .map(|i| format!("{} {} {:?}", events::plain_name(&i.title), i.date, i.start))
        .collect();
    let mut theirs: Vec<String> = f
        .on(d("2027-01-01"), d("2028-12-01"))
        .iter()
        .map(|o| {
            let s = (!o.all_day).then(|| o.start.format("%H:%M").to_string());
            format!("{} {} {s:?}", f.events[o.event].title, o.start.date())
        })
        .collect();
    let mut mine = mine;
    mine.sort();
    theirs.sort();
    assert_eq!(mine, theirs);
    let dentist = f
        .events
        .iter()
        .find(|e| e.title.starts_with("Dentist"))
        .unwrap();
    assert_eq!(
        dentist.location.as_deref(),
        Some("High Street 1, back door")
    );

    let out = tempfile::tempdir().unwrap();
    let r = call(
        &v,
        "calendars.export",
        json!({ "path": "Meetings.md", "folder": out.path() }),
    );
    assert_eq!(r["events"], 5);
    assert!(out.path().join("Meetings.ics").exists());
    // Again, it is replaced; another program's file of that name is left alone.
    let again = |f: &str| {
        let r = call(
            &v,
            "calendars.export",
            json!({ "path": "Meetings.md", "folder": out.path() }),
        );
        assert!(r["path"].as_str().unwrap().ends_with(f), "{r}");
    };
    again("Meetings.ics");
    std::fs::write(out.path().join("Meetings.ics"), "theirs").unwrap();
    again("Meetings 2.ics");
    assert_eq!(
        std::fs::read_to_string(out.path().join("Meetings.ics")).unwrap(),
        "theirs"
    );
    assert!(
        fails(
            &v,
            "calendars.export",
            json!({ "path": "Plain.md", "folder": out.path() })
        )
        .contains("no events")
    );
}
