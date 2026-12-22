//! Ox core: vault access, parsing, the index, link maintenance and the RPC surface shared by
//! the desktop app, `ox serve` and (later) the MCP server.

pub mod agent;
pub mod agent_changes;
pub mod bases;
pub mod cite;
pub mod comments;
pub mod config;
pub mod daily;
pub mod dates;
pub mod depth;
pub mod export;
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
pub mod sendto;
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
#[cfg(feature = "desktop")]
pub mod term;
#[cfg(not(feature = "desktop"))]
#[path = "term_none.rs"]
pub mod term;
#[cfg(feature = "desktop")]
#[doc(hidden)]
pub mod testacp;
#[cfg(feature = "desktop")]
#[doc(hidden)]
pub mod testkernel;
pub mod timeline;
pub mod vault;
pub mod watch;
pub mod widgets;
pub mod yamlw;

pub use vault::{Event, Vault};

/// The Logbook's rules, for Ox's command line.
pub use ox_logbook;
