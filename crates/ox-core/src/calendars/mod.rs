//! Calendars from elsewhere (P25, phase B): iCalendar (`.ics`) addresses, as Outlook on the web
//! and Google Calendar publish them, shown read-only beside the vault's own events; and `.ics`
//! files read and written.
//!
//! - `ics.rs` reads the format, with its time zones, into the events of any days;
//! - `rules.rs` works out `RRULE`s, and puts them in Ox's words and back;
//! - `sync.rs` fetches the calendars and keeps this device's copies;
//! - `files.rs` imports and exports.
//!
//! Which calendars there are is this device's own setting (`[plugins.timeline.calendars.<id>]`,
//! one of `config::DEVICE_KEYS`): anyone who has such an address can read the calendar, so it
//! never goes into the vault, and neither do the copies. All of it needs the `ics` feature,
//! which goes with the timeline plugin; without it there are no calendars and no `rrule`.

#[cfg(feature = "ics")]
mod files;
#[cfg(feature = "ics")]
pub mod ics;
#[cfg(feature = "ics")]
mod rules;
#[cfg(feature = "ics")]
mod sync;
#[cfg(all(test, feature = "ics"))]
mod tests;

#[cfg(feature = "ics")]
pub use rules::{days_of, words};
#[cfg(feature = "ics")]
pub use sync::{Calendar, State, dispatch, on_config};

use chrono::NaiveDate;

/// What stands before a calendar's ID where an event of the vault has its note's path.
pub const PREFIX: &str = "calendar:";

/// An `RRULE` in the words Ox repeats events by.
#[derive(Debug, PartialEq, Clone)]
pub struct Words {
    pub repeat: String,
    /// The first day the rule gives, and the last if it ends.
    pub first: NaiveDate,
    pub until: Option<NaiveDate>,
}

#[cfg(not(feature = "ics"))]
pub use off::*;

/// Stand-ins for a build without the feature.
#[cfg(not(feature = "ics"))]
mod off {
    use super::Words;
    use crate::events::Item;
    use crate::vault::{Error, Result, Vault};
    use chrono::NaiveDate;
    use serde_json::Value;

    #[derive(Default)]
    pub struct State {}
    pub struct Calendar {
        pub id: String,
    }

    impl Calendar {
        pub fn name(&self) -> &str {
            ""
        }
        pub fn color(&self) -> &str {
            ""
        }
        pub fn items(&self, _from: NaiveDate, _to: NaiveDate) -> Vec<Item> {
            vec![]
        }
        pub fn holds(&self, _uid: &str, _day: Option<NaiveDate>) -> bool {
            false
        }
    }

    pub fn words(_rule: &str, _start: NaiveDate) -> Option<Words> {
        None
    }
    pub fn days_of(
        _rule: &str,
        _start: NaiveDate,
        _from: NaiveDate,
        _to: NaiveDate,
    ) -> Option<Vec<NaiveDate>> {
        None
    }
    pub fn on_config(_v: &Vault) {}
    pub fn dispatch(_v: &Vault, method: &str, _p: Value) -> Result<Value> {
        Err(Error::Invalid(format!(
            "{method}: this build of Ox has no calendars from elsewhere"
        )))
    }
}
