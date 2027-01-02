//! Ox core: vault access, parsing, the index, link maintenance and the RPC surface shared by
//! the desktop app, `ox serve` and (later) the MCP server.

pub mod agent;
pub mod agent_changes;
pub mod bases;
pub mod calendars;
pub mod cite;
pub mod comments;
pub mod config;
pub mod daily;
pub mod dates;
pub mod depth;
pub mod eventedit;
pub mod events;
pub mod export;
pub mod extensions;
pub mod extract;
pub mod flashcards;
pub mod git;
pub mod github;
pub mod graph;
pub mod guard;
pub mod hotkeys;
pub mod inbox;
pub mod index;
pub mod instance;
pub mod jinja;
pub mod kernel;
pub mod library;
pub mod links;
pub mod lint;
pub mod linter;
pub mod logbook;
pub mod mcp;
pub mod notebook;
pub mod pandoc;
pub mod parse;
pub mod people;
pub mod query;
pub mod reminders;
pub mod rpc;
pub mod schema;
pub mod search;
pub mod sections;
pub mod sendto;
pub mod setup;
pub mod sources;
pub mod switcher;
pub mod syncthing;
pub mod tagreg;
pub mod taskdeps;
pub mod taskgraph;
pub mod taskquery;
pub mod tasks;
pub mod team;
pub mod template;
#[cfg(all(feature = "terminal", not(target_os = "android")))]
pub mod term;
#[cfg(not(all(feature = "terminal", not(target_os = "android"))))]
#[path = "term_none.rs"]
pub mod term;
#[cfg(feature = "desktop")]
#[doc(hidden)]
pub mod testacp;
#[cfg(all(feature = "kernels", not(target_os = "android")))]
#[doc(hidden)]
pub mod testkernel;
pub mod timeline;
pub mod vault;
pub mod watch;
pub mod widgets;
pub mod yamlw;

pub use vault::{Event, Vault};

/// Ox's version, with the plugins left out of this build (set by the Makefile), so that a
/// problem report says which Ox it was: `1.12.0 (without github, team)`.
pub fn build_version() -> &'static str {
    static V: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let v = env!("CARGO_PKG_VERSION");
        match option_env!("OX_LEFT_OUT").filter(|s| !s.is_empty()) {
            Some(out) => format!("{v} (without {})", out.replace(',', ", ")),
            None => v.to_string(),
        }
    });
    &V
}

/// The Logbook's rules, for Ox's command line.
pub use ox_logbook;
