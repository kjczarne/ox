//! Regular expressions for every thread at once. A `Regex` shared between threads makes them
//! take turns at its cache, which reading a large logbook on every core (`tree::in_parallel`)
//! spends most of its time waiting on; a [`Pattern`] gives each thread its own copy.

use regex::{Captures, Regex};
use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::LazyLock;

pub struct Pattern {
    shared: LazyLock<Regex>,
}

thread_local! {
    /// This thread's copies, by the pattern's address.
    static COPIES: RefCell<Vec<(usize, Rc<Regex>)>> = const { RefCell::new(Vec::new()) };
}

impl Pattern {
    pub const fn new(f: fn() -> Regex) -> Pattern {
        Pattern {
            shared: LazyLock::new(f),
        }
    }

    /// `f` with this thread's copy.
    pub fn with<R>(&'static self, f: impl FnOnce(&Regex) -> R) -> R {
        let key = self as *const Pattern as usize;
        let re = COPIES.with(|c| {
            let mut c = c.borrow_mut();
            match c.iter().find(|(k, _)| *k == key) {
                Some((_, re)) => re.clone(),
                None => {
                    // A clone shares the compiled program, with a cache of its own.
                    let re = Rc::new((*self.shared).clone());
                    c.push((key, re.clone()));
                    re
                }
            }
        });
        f(&re)
    }

    pub fn is_match(&'static self, s: &str) -> bool {
        self.with(|r| r.is_match(s))
    }

    pub fn captures<'h>(&'static self, s: &'h str) -> Option<Captures<'h>> {
        self.with(|r| r.captures(s))
    }

    /// Every match's captures, in order.
    pub fn captures_all<'h>(&'static self, s: &'h str) -> Vec<Captures<'h>> {
        self.with(|r| r.captures_iter(s).collect())
    }

    pub fn replace_all<'h>(&'static self, s: &'h str, with: &str) -> Cow<'h, str> {
        self.with(|r| r.replace_all(s, with))
    }
}
